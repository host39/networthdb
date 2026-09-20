import type { Account } from "@core/domains/account/entities/account";
import type { AccountRepository } from "@core/domains/account/repositories/account-repository";
import type { AccountService } from "@core/domains/account/services/account-service";
import type { StatementsServices } from "@core/domains/account/statements/embedded/statements-services";
import type { Statement } from "@core/domains/account/statements/types";
import type { TransactionService } from "@core/domains/account/transactions/services/transaction-service";
import type { UserDataKeyLoader } from "@core/ports/encryption";

function statementNeedsTransactionIngest(statement: Statement): boolean {
  return statement.transactionsSynced !== true && statement.formats.includes("transactions");
}

function referencedTransactionImportIds(statements: Statement[]): Set<string> {
  const referencedImportIds = new Set<string>();
  for (const statement of statements) {
    if (typeof statement.transactionsImportId === "string") {
      referencedImportIds.add(statement.transactionsImportId);
    }
  }
  return referencedImportIds;
}

export class LedgerIngestService {
  constructor(
    private readonly statements: StatementsServices,
    private readonly keys: UserDataKeyLoader,
    private readonly accountService: AccountService,
    private readonly accounts: AccountRepository,
    private readonly transactions: TransactionService
  ) {}

  async ingestUnsyncedForAccount(
    userId: string,
    account: Account,
    shouldCancel: () => boolean
  ): Promise<void> {
    if (shouldCancel()) {
      return;
    }

    await this.accountService.ensureSystemAccounts(userId);

    const [unknown, dataKey] = await Promise.all([
      this.requireUnknownAccount(userId),
      this.keys.get(userId),
    ]);
    const list = this.statements.engine.readAccountStatements({
      userId,
      dataKey,
      account,
    });

    await this.pruneUnreferencedImports(userId, account.id, list.statements);
    await this.ingestUnsyncedStatements(
      userId,
      account,
      unknown.id,
      dataKey,
      list.statements,
      shouldCancel
    );
  }

  private async requireUnknownAccount(userId: string): Promise<Account> {
    const unknownAccounts = await this.accounts.findByFilters({ userId, accountType: "unknown" });
    const unknown = unknownAccounts[0];
    if (!unknown) {
      throw new Error("core.transaction.ingest.unknown-missing");
    }
    return unknown;
  }

  private async pruneUnreferencedImports(
    userId: string,
    accountId: string,
    statements: Statement[]
  ): Promise<void> {
    const needsIngest = statements.some(statementNeedsTransactionIngest);
    if (!needsIngest) {
      return;
    }
    await this.transactions.deleteUnreferencedImports(
      userId,
      accountId,
      referencedTransactionImportIds(statements)
    );
  }

  private async ingestUnsyncedStatements(
    userId: string,
    account: Account,
    unknownAccountId: string,
    dataKey: Buffer | null,
    statements: Statement[],
    shouldCancel: () => boolean
  ): Promise<void> {
    for (const statement of statements) {
      if (shouldCancel()) {
        return;
      }
      await this.ingestStatementTransactions(userId, account, unknownAccountId, dataKey, statement);
    }
  }

  private async ingestStatementTransactions(
    userId: string,
    account: Account,
    unknownAccountId: string,
    dataKey: Buffer | null,
    statement: Statement
  ): Promise<void> {
    if (statement.transactionsSynced === true) {
      return;
    }
    if (!statement.formats.includes("transactions")) {
      return;
    }

    const buffer = this.statements.engine.readStatementFile({
      userId,
      dataKey,
      accountType: account.accountType,
      accountId: account.id,
      format: "transactions",
      statementDate: statement.statementDate,
    });
    if (buffer === null) {
      return;
    }

    const csvText = buffer.toString("utf8");
    const importId = await this.transactions.ingestVaultCsv(
      userId,
      account.id,
      unknownAccountId,
      csvText,
      statement.transactionsImportId
    );

    this.statements.engine.setTransactionsSync({
      userId,
      dataKey,
      account,
      period: statement.statementDate,
      transactionsSynced: true,
      transactionsImportId: importId,
    });
  }
}
