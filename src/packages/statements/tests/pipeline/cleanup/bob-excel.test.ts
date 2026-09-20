import { afterEach, describe, expect, test } from "bun:test";
import { mkdtempSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Account } from "@core/domains/account/entities/account";
import { PipelineRun } from "@core/domains/account/statements/entities/pipeline";
import { resolvePeriodKeyWithSource } from "@statements/banks/shared/period";
import type { StatementsEngineConfig } from "@statements/config/runtime";
import { openVaultStore } from "@statements/config/runtime";
import { isAnnualPeriod } from "@statements/period/statement-period";
import { AlertKind } from "@statements/pipeline/jobs/alerts";
import { runCleanup } from "@statements/pipeline/stages/cleanup/index";
import { buildAccountMetadata } from "@statements/pipeline/stages/metadata/build";
import { runParse } from "@statements/pipeline/stages/parse/index";
import {
  statementRelativePath,
  statementTxtRelative,
  transactionsCsvRelative,
} from "@statements/storage/vault/path";
import { buildBobWorkbook } from "@tests/statements/helpers/bob-xlsx";
import { encryptSpreadsheet } from "@tests/statements/helpers/office-crypto-encrypt";

const PASSWORD = "workbook";
const PDF_TEXT = [
  "Statement Date : 16/03/2026",
  "Statement Period : 17 Feb, 2026 to 16 Mar, 2026",
  "Purchases/Debits",
  "999.00 0.00 0.00 100.00",
  "01/03/2026 REF1 Coffee INR 1.00 10.00 DR",
].join("\n");
const EXCEL_TEXT = [
  "Card Type : RUPAY RUPAY EASY CREDIT CARD",
  "Statement Date : 16/03/2026",
  "Statement Period : 17 Feb, 2026 to 16 Mar, 2026",
  "Transaction Details",
  "Purchases/Debits",
  "234.00 234.00 0.00 0.00",
  "18/02/2026 BBPS-PAYMENT INR 234.00 234.00 CR",
].join("\n");

describe("bob excel cleanup", () => {
  let root = "";

  afterEach(() => {
    if (root) {
      rmSync(root, { recursive: true, force: true });
      root = "";
    }
  });

  function config(): StatementsEngineConfig {
    root = mkdtempSync(join(tmpdir(), "ndb-bob-xlsx-"));
    return {
      filestorePath: root,
      encryptAtRest: false,
      logLevel: "info",
      environment: "local",
    };
  }

  function pipeline(passwords: string[] = [PASSWORD]) {
    const account = Account.create({
      userId: "user-1",
      accountType: "credit_card",
      bank: "bob",
      variant: "default",
      openingDate: "2020-01-01",
      accountNumber: "fixture",
      passwords,
    });
    return PipelineRun.createSync({
      jobId: "job-1",
      userId: account.userId,
      account,
      sources: [],
      financialYear: null,
      dataKey: null,
      trace: false,
    });
  }

  test("imports an encrypted monthly workbook", async () => {
    const engineConfig = config();
    const run = pipeline();
    const stagingDir = mkdtempSync(join(tmpdir(), "ndb-bob-stage-"));
    try {
      const workbook = await buildBobWorkbook();
      writeFileSync(
        join(stagingDir, "2026-11-07.xlsx"),
        encryptSpreadsheet(workbook, PASSWORD, 1000)
      );
      const result = await runCleanup(run, engineConfig, stagingDir);
      const store = openVaultStore(engineConfig, run.userId, null);
      const stored = store.readBytes(
        statementRelativePath(run.account.accountType, run.account.id, "2026-03", "csv")
      );
      const parsed = await runParse(run, engineConfig, result.preparedStatements);
      const transactions = store.readBytes(
        transactionsCsvRelative(run.account.accountType, run.account.id, "2026-03")
      );

      expect(result.preparedStatements.map((statement) => statement.period)).toEqual(["2026-03"]);
      expect(stored?.toString("utf8")).toContain("BBPS-PAYMENT");
      expect(stored?.toString("utf8")).toContain("234.00 234.00 0.00 0.00");
      expect(parsed.rowCount).toBe(2);
      expect(transactions?.toString("utf8")).toContain("BBPS-PAYMENT");
      expect(readdirSync(stagingDir).some((name) => name.endsWith(".xlsx"))).toBe(false);
    } finally {
      rmSync(stagingDir, { recursive: true, force: true });
    }
  });

  test("warns when staged csv text has no statement period", async () => {
    const engineConfig = config();
    const run = pipeline();
    const stagingDir = mkdtempSync(join(tmpdir(), "ndb-bob-unknown-"));
    try {
      writeFileSync(join(stagingDir, "notes.csv"), "not a statement");
      const result = await runCleanup(run, engineConfig, stagingDir);
      expect(result.prepared).toBe(0);
      expect(result.warnings.map((warning) => warning.kind)).toEqual([
        AlertKind.UnknownStatementPeriod,
      ]);
      expect(result.warnings[0]?.message).toContain("notes.csv");
    } finally {
      rmSync(stagingDir, { recursive: true, force: true });
    }
  });

  test("leaves a workbook in place when every password fails", async () => {
    const engineConfig = config();
    const run = pipeline(["nope"]);
    const stagingDir = mkdtempSync(join(tmpdir(), "ndb-bob-locked-"));
    try {
      writeFileSync(
        join(stagingDir, "2026-11-07.xlsx"),
        encryptSpreadsheet(await buildBobWorkbook(), PASSWORD, 1000)
      );
      const result = await runCleanup(run, engineConfig, stagingDir);
      expect(result.prepared).toBe(0);
      expect(result.warnings.some((warning) => warning.kind === AlertKind.PdfOpenFailed)).toBe(
        true
      );
      expect(readdirSync(stagingDir).some((name) => name.endsWith(".xlsx"))).toBe(true);
    } finally {
      rmSync(stagingDir, { recursive: true, force: true });
    }
  });

  test("uses the monthly excel ledger and warns when the pdf disagrees", async () => {
    const engineConfig = config();
    const run = pipeline();
    const store = openVaultStore(engineConfig, run.userId, null);
    const account = run.account;
    store.writeBytes(
      statementRelativePath(account.accountType, account.id, "2026-03", "pdf"),
      Buffer.from("%PDF-1.4")
    );
    store.writeBytes(
      statementTxtRelative(account.accountType, account.id, "2026-03"),
      Buffer.from(PDF_TEXT)
    );
    store.writeBytes(
      statementRelativePath(account.accountType, account.id, "2026-03", "csv"),
      Buffer.from(EXCEL_TEXT)
    );

    const stagingDir = mkdtempSync(join(tmpdir(), "ndb-bob-mismatch-"));
    try {
      const result = await runCleanup(run, engineConfig, stagingDir);
      const parsed = await runParse(run, engineConfig, []);
      const metadata = buildAccountMetadata(store, account, null, []);
      const statement = metadata.statements.find((item) => item.statement_date === "2026-03");
      const transactions = store
        .readBytes(transactionsCsvRelative(account.accountType, account.id, "2026-03"))
        ?.toString("utf8");

      expect(result.warnings.map((warning) => warning.kind)).toEqual([
        AlertKind.StatementSourceMismatch,
      ]);
      expect(result.warnings[0]?.message).toContain("2026-03");
      expect(result.warnings[0]?.message).toContain("opening balance");
      expect(parsed.rowCount).toBe(1);
      expect(transactions).toContain("BBPS-PAYMENT");
      expect(transactions).not.toContain("Coffee");
      expect(statement?.opening_balance).toBe("234.00");
      expect(statement?.closing_balance).toBe("0.00");
    } finally {
      rmSync(stagingDir, { recursive: true, force: true });
    }
  });

  test("a matching monthly pair produces no warning", async () => {
    const engineConfig = config();
    const run = pipeline();
    const store = openVaultStore(engineConfig, run.userId, null);
    const account = run.account;
    store.writeBytes(
      statementRelativePath(account.accountType, account.id, "2026-03", "pdf"),
      Buffer.from("%PDF-1.4")
    );
    store.writeBytes(
      statementTxtRelative(account.accountType, account.id, "2026-03"),
      Buffer.from(EXCEL_TEXT)
    );
    store.writeBytes(
      statementRelativePath(account.accountType, account.id, "2026-03", "csv"),
      Buffer.from(EXCEL_TEXT)
    );

    const stagingDir = mkdtempSync(join(tmpdir(), "ndb-bob-match-"));
    try {
      const result = await runCleanup(run, engineConfig, stagingDir);
      expect(result.warnings).toEqual([]);
    } finally {
      rmSync(stagingDir, { recursive: true, force: true });
    }
  });

  test("an annual excel file is not compared and does not replace the monthly pdf", async () => {
    const engineConfig = config();
    const run = pipeline();
    const store = openVaultStore(engineConfig, run.userId, null);
    const account = run.account;
    const annualText = `Annual Statement : yes\n${EXCEL_TEXT}`;
    const [annualPeriod] = resolvePeriodKeyWithSource(annualText, "annual.csv", account);
    store.writeBytes(
      statementRelativePath(account.accountType, account.id, "2026-03", "pdf"),
      Buffer.from("%PDF-1.4")
    );
    store.writeBytes(
      statementTxtRelative(account.accountType, account.id, "2026-03"),
      Buffer.from(PDF_TEXT)
    );
    store.writeBytes(
      statementRelativePath(account.accountType, account.id, annualPeriod, "csv"),
      Buffer.from(annualText)
    );

    const stagingDir = mkdtempSync(join(tmpdir(), "ndb-bob-annual-"));
    try {
      const result = await runCleanup(run, engineConfig, stagingDir);
      const parsed = await runParse(run, engineConfig, []);
      const monthly = store
        .readBytes(transactionsCsvRelative(account.accountType, account.id, "2026-03"))
        ?.toString("utf8");

      expect(isAnnualPeriod(annualPeriod)).toBe(true);
      expect(annualPeriod).not.toBe("2026-03");
      expect(
        result.warnings.some((warning) => warning.kind === AlertKind.StatementSourceMismatch)
      ).toBe(false);
      expect(parsed.parsedPeriods).toContain("2026-03");
      expect(monthly).toContain("Coffee");
      expect(monthly).not.toContain("BBPS-PAYMENT");
    } finally {
      rmSync(stagingDir, { recursive: true, force: true });
    }
  });
});
