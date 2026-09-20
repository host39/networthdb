import { afterEach, describe, expect, test } from "bun:test";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Account } from "@core/domains/account/entities/account";
import { PipelineRun } from "@core/domains/account/statements/entities/pipeline";
import type { StatementsEngineConfig } from "@statements/config/runtime";
import { openVaultStore } from "@statements/config/runtime";
import type { PreparedStatement } from "@statements/pipeline/stages/cleanup/models";
import { runParse } from "@statements/pipeline/stages/parse/index";
import {
  statementRelativePath,
  statementTxtRelative,
  transactionsCsvRelative,
} from "@statements/storage/vault/path";

const BOB_ROW = "01/01/2024 REF123 Coffee INR 1.00 10.00 DR";

describe("runParse csv rows", () => {
  let filestorePath = "";

  afterEach(() => {
    if (filestorePath) {
      rmSync(filestorePath, { recursive: true, force: true });
      filestorePath = "";
    }
  });

  function config(): StatementsEngineConfig {
    filestorePath = mkdtempSync(join(tmpdir(), "ndb-parse-csv-"));
    return {
      filestorePath,
      encryptAtRest: false,
      logLevel: "info",
      environment: "local",
    };
  }

  function pipeline(): PipelineRun {
    const account = Account.create({
      userId: "user-1",
      accountType: "credit_card",
      bank: "bob",
      variant: "easy",
      openingDate: "2020-01-01",
      accountNumber: "fixture",
      passwords: [],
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

  test("csv rows replace an empty pdf parse for the same period", async () => {
    const engineConfig = config();
    const run = pipeline();
    const prepared: PreparedStatement[] = [
      {
        period: "2024-01",
        cleanedText: "statement summary only",
        pdfBytes: Buffer.from("pdf"),
        sourceCsv: null,
      },
      {
        period: "2024-01",
        cleanedText: BOB_ROW,
        pdfBytes: null,
        sourceCsv: Buffer.from(BOB_ROW),
      },
    ];

    const result = await runParse(run, engineConfig, prepared);
    const store = openVaultStore(engineConfig, run.userId, null);
    const written = store.readBytes(
      transactionsCsvRelative(run.account.accountType, run.account.id, "2024-01")
    );

    expect(result.rowCount).toBe(1);
    expect(written?.toString("utf8")).toContain("Coffee");
  });

  test("parses a statement csv already stored in the vault", async () => {
    const engineConfig = config();
    const run = pipeline();
    const store = openVaultStore(engineConfig, run.userId, null);
    store.writeBytes(
      statementRelativePath(run.account.accountType, run.account.id, "2024-02", "csv"),
      Buffer.from(BOB_ROW)
    );

    const result = await runParse(run, engineConfig, []);
    const written = store.readBytes(
      transactionsCsvRelative(run.account.accountType, run.account.id, "2024-02")
    );

    expect(result.parsedPeriods).toContain("2024-02");
    expect(result.rowCount).toBe(1);
    expect(written?.toString("utf8")).toContain("Coffee");
  });

  test("a monthly excel extract replaces pdf rows for the same period", async () => {
    const engineConfig = config();
    const run = pipeline();
    const prepared: PreparedStatement[] = [
      {
        period: "2024-01",
        cleanedText: BOB_ROW,
        pdfBytes: Buffer.from("pdf"),
        sourceCsv: null,
      },
      {
        period: "2024-01",
        cleanedText: "02/01/2024 BBPS-PAYMENT INR 5.00 5.00 CR",
        pdfBytes: null,
        sourceCsv: Buffer.from("excel"),
      },
    ];

    const result = await runParse(run, engineConfig, prepared);
    const store = openVaultStore(engineConfig, run.userId, null);
    const written = store
      .readBytes(transactionsCsvRelative(run.account.accountType, run.account.id, "2024-01"))
      ?.toString("utf8");

    expect(result.rowCount).toBe(1);
    expect(written).toContain("BBPS-PAYMENT");
    expect(written).not.toContain("Coffee");
  });

  test("an annual excel extract does not replace the monthly pdf", async () => {
    const engineConfig = config();
    const run = pipeline();
    const store = openVaultStore(engineConfig, run.userId, null);
    const account = run.account;
    store.writeBytes(
      statementRelativePath(account.accountType, account.id, "2024-03", "pdf"),
      Buffer.from("%PDF-1.4")
    );
    store.writeBytes(
      statementTxtRelative(account.accountType, account.id, "2024-03"),
      Buffer.from(BOB_ROW)
    );
    store.writeBytes(
      statementRelativePath(account.accountType, account.id, "2024-03", "csv"),
      Buffer.from("Annual Statement : yes\n02/01/2024 REF9 Other INR 5.00 5.00 CR")
    );

    const result = await runParse(run, engineConfig, []);
    const written = store
      .readBytes(transactionsCsvRelative(account.accountType, account.id, "2024-03"))
      ?.toString("utf8");

    expect(result.parsedPeriods).toContain("2024-03");
    expect(written).toContain("Coffee");
    expect(written).not.toContain("Other");
  });

  test("an HDFC annual statement removes covered monthly transaction rows", async () => {
    filestorePath = mkdtempSync(join(tmpdir(), "ndb-parse-hdfc-annual-"));
    const engineConfig: StatementsEngineConfig = {
      filestorePath,
      encryptAtRest: false,
      logLevel: "info",
      environment: "local",
    };
    const account = Account.create({
      userId: "user-1",
      accountType: "credit_card",
      bank: "hdfc",
      variant: "diners-privilege",
      openingDate: "2023-12-21",
      accountNumber: "361010XXXX3847",
      passwords: [],
    });
    const run = PipelineRun.createSync({
      jobId: "job-hdfc-annual",
      userId: account.userId,
      account,
      sources: [],
      financialYear: null,
      dataKey: null,
      trace: false,
    });

    const annualText = [
      "Year End Statement & Summary",
      "Account Summary for the period from APRIL-25 to MARCH-26",
      "04-May-2025 AMAZON SELLER SERVICES MUMBAI 12,345.67 DR 00361010XXXX3847",
      "22-May-2025 ONLINE TRF - PYMT RECD - THANK YOU 10,000.00 CR 00361010XXXX3847",
    ].join("\n");
    const monthlyText = "20/05/2025 AMAZON SELLER SERVICES MUMBAI 12345.67 DR";

    const prepared: PreparedStatement[] = [
      {
        period: "FY25-2026",
        cleanedText: annualText,
        pdfBytes: Buffer.from("%PDF-1.4"),
        sourceCsv: null,
      },
      {
        period: "2025-05",
        cleanedText: monthlyText,
        pdfBytes: Buffer.from("%PDF-1.4"),
        sourceCsv: null,
      },
    ];

    const result = await runParse(run, engineConfig, prepared);
    const store = openVaultStore(engineConfig, run.userId, null);
    const annualCsv = store
      .readBytes(transactionsCsvRelative(account.accountType, account.id, "FY25-2026"))
      ?.toString("utf8");
    const monthlyCsv = store
      .readBytes(transactionsCsvRelative(account.accountType, account.id, "2025-05"))
      ?.toString("utf8");

    expect(result.parsedPeriods).toContain("FY25-2026");
    expect(result.parsedPeriods).toContain("2025-05");
    expect(annualCsv).toContain("AMAZON SELLER SERVICES MUMBAI");
    expect(annualCsv).toContain("12345.67");
    expect(monthlyCsv).not.toContain("AMAZON SELLER SERVICES MUMBAI");
  });

  test("an ICICI annual statement removes covered monthly transaction rows", async () => {
    filestorePath = mkdtempSync(join(tmpdir(), "ndb-parse-icici-annual-"));
    const engineConfig: StatementsEngineConfig = {
      filestorePath,
      encryptAtRest: false,
      logLevel: "info",
      environment: "local",
    };
    const account = Account.create({
      userId: "user-1",
      accountType: "credit_card",
      bank: "icici",
      variant: "platinum",
      openingDate: "2020-01-01",
      accountNumber: "4315XXXX6005",
      passwords: [],
    });
    const run = PipelineRun.createSync({
      jobId: "job-icici-annual",
      userId: account.userId,
      account,
      sources: [],
      financialYear: null,
      dataKey: null,
      trace: false,
    });

    const annualText = [
      '"Transaction Details:"',
      '"Date","Sr.No.","Transaction Details","Reward Point Header","Intl.Amount","Amount(in Rs)","BillingAmountSign"',
      '"08-MAY-25","2","SAMPLE MERCHANT NOIDA","5","0.00","1,000.00","1,000.00"',
      '"MESSAGE Details:"',
    ].join("\n");
    const monthlyText = [
      "15/03/2025 111 OUTSIDE MERCHANT 50.00 DR",
      "20/05/2025 222 SAMPLE MERCHANT NOIDA 1000.00 DR",
    ].join("\n");

    const prepared: PreparedStatement[] = [
      {
        period: "FY25-2026",
        cleanedText: annualText,
        pdfBytes: null,
        sourceCsv: Buffer.from(annualText),
      },
      {
        period: "2025-05",
        cleanedText: monthlyText,
        pdfBytes: Buffer.from("%PDF-1.4"),
        sourceCsv: null,
      },
    ];

    const result = await runParse(run, engineConfig, prepared);
    const store = openVaultStore(engineConfig, run.userId, null);
    const annualCsv = store
      .readBytes(transactionsCsvRelative(account.accountType, account.id, "FY25-2026"))
      ?.toString("utf8");
    const monthlyCsv = store
      .readBytes(transactionsCsvRelative(account.accountType, account.id, "2025-05"))
      ?.toString("utf8");

    expect(result.parsedPeriods).toContain("FY25-2026");
    expect(result.parsedPeriods).toContain("2025-05");
    expect(annualCsv).toContain("SAMPLE MERCHANT NOIDA");
    expect(annualCsv).toContain("1000.00");
    expect(monthlyCsv).toContain("OUTSIDE MERCHANT");
    expect(monthlyCsv).not.toContain("SAMPLE MERCHANT NOIDA");
  });
});
