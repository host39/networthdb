import { join } from "node:path";
import type {
  StatementEngine,
  StatementYearLayout,
  UploadSourceFormat,
  WriteUploadInput,
} from "@ndb/core";
import { ValidationError } from "@ndb/core";
import { listHandlers, tryGetHandler } from "@statements/banks/handlers/index";
import type { BankHandlerKey } from "@statements/banks/handlers/registry";
import {
  ensureEngineDirectories,
  openVaultStore,
  type StatementsEngineConfig,
} from "@statements/config/runtime";
import { ZipArchiveError } from "@statements/ingest/zip/index";
import {
  processDeleteJob,
  processPipelineJob,
  processUploadJob,
} from "@statements/pipeline/jobs/process";
import { setTransactionsSyncForPeriod } from "@statements/pipeline/stages/metadata/transactions-sync";
import { isValidStatementPeriod, saveUploadedZip } from "@statements/pipeline/stages/upload/index";
import { readStatementFile, statementFileExists } from "@statements/storage/read/files";
import { readStoredMetadata, toStatementList } from "@statements/storage/read/metadata";
import { accountWorkspace, ensureDir, writeFile } from "@statements/storage/vault/workspace";

function createEngine(config: StatementsEngineConfig): StatementEngine {
  return {
    listBanks() {
      return listHandlers().map(({ bank, variant }: BankHandlerKey) => ({
        key: `${bank}/${variant}`,
        bank,
        variant: variant === "default" ? null : variant,
        accountType: "credit_card",
      }));
    },
    statementYearLayout(input) {
      const display = tryGetHandler(input.bank, input.variant)?.yearDisplay();
      return (display === "fiscal_year" ? "fiscal_year" : "calendar_year") as StatementYearLayout;
    },
    processPipeline(pipeline, shouldCancel, onLogLine) {
      return processPipelineJob(config, pipeline, shouldCancel, onLogLine);
    },
    processUpload(pipeline, shouldCancel, onLogLine) {
      return processUploadJob(config, pipeline, shouldCancel, onLogLine);
    },
    readAccountStatements(input) {
      const store = openVaultStore(config, input.userId, input.dataKey);
      const stored = readStoredMetadata(store, input.account);
      return toStatementList(stored, input.account, store);
    },
    readStatementFile(input) {
      const store = openVaultStore(config, input.userId, input.dataKey);
      return readStatementFile(store, input);
    },
    statementFileExists(input) {
      const store = openVaultStore(config, input.userId, input.dataKey);
      return statementFileExists(store, input, input.userId);
    },
    async writeUpload(input: WriteUploadInput) {
      const stagingDir = accountWorkspace(input.userId, input.accountType, input.accountId);
      ensureDir(stagingDir);
      const format = input.format as UploadSourceFormat;

      if (format === "pdf" || format === "csv") {
        if (!input.statementDate || !isValidStatementPeriod(input.statementDate)) {
          throw new ValidationError("Statement period is invalid.", { field: "statementDate" });
        }
        const relative = `manual__${input.statementDate}.${format}`;
        writeFile(join(stagingDir, relative), input.data);
        return { relative };
      }

      if (format === "zip") {
        // A bad archive is the uploader's mistake (wrong password, no CSV inside, too large), so
        // it is reported to them as such instead of as a server failure.
        const written = await saveUploadedZip(
          stagingDir,
          {
            bank: input.bank,
            variant: input.variant,
            passwords: input.passwords,
          },
          input.data
        ).catch((error: unknown) => {
          if (error instanceof ZipArchiveError) {
            throw new ValidationError(`Could not read the ZIP file: ${error.message}.`, {
              field: "file",
            });
          }
          throw error;
        });
        const relative = written[0]?.split("/").pop() ?? input.filename;
        return { relative };
      }

      throw new ValidationError("Upload format is invalid.", { field: "format" });
    },
    deleteAccountStatements(pipeline, onLogLine) {
      return processDeleteJob(config, pipeline, undefined, onLogLine);
    },
    setTransactionsSync(input) {
      const store = openVaultStore(config, input.userId, input.dataKey);
      setTransactionsSyncForPeriod(
        store,
        input.account,
        input.period,
        input.transactionsSynced,
        input.transactionsImportId
      );
    },
  };
}

export function createStatementEngine(config: StatementsEngineConfig): StatementEngine {
  ensureEngineDirectories(config);
  return createEngine(config);
}
