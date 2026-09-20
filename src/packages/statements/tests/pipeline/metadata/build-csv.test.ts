import { afterEach, describe, expect, test } from "bun:test";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Account } from "@core/domains/account/entities/account";
import { buildAccountMetadata } from "@statements/pipeline/stages/metadata/build";
import { computeBalanceGaps } from "@statements/pipeline/stages/metadata/coverage";
import {
  statementRelativePath,
  statementTxtRelative,
  transactionsCsvRelative,
} from "@statements/storage/vault/path";
import { VaultStore } from "@statements/storage/vault/store";

const FIXTURES_ROOT = join(import.meta.dir, "..", "..", "fixtures");

function readFixture(...parts: string[]): string {
  return readFileSync(join(FIXTURES_ROOT, ...parts), "utf8");
}

describe("buildAccountMetadata csv periods", () => {
  let tenantRoot = "";

  afterEach(() => {
    if (tenantRoot) {
      rmSync(tenantRoot, { recursive: true, force: true });
      tenantRoot = "";
    }
  });

  test("includes a statement csv and a transactions csv with no pdf", () => {
    tenantRoot = mkdtempSync(join(tmpdir(), "ndb-meta-csv-"));
    const store = new VaultStore({ tenantRoot, encryptAtRest: false, dataKey: null });
    const account = Account.create({
      userId: "user-1",
      accountType: "credit_card",
      bank: "bob",
      variant: "easy",
      openingDate: "2020-01-01",
      accountNumber: "fixture",
      passwords: [],
    });

    store.writeBytes(
      statementRelativePath(account.accountType, account.id, "2024-01", "csv"),
      Buffer.from("statement,csv\n")
    );
    store.writeBytes(
      transactionsCsvRelative(account.accountType, account.id, "2024-02"),
      Buffer.from("Date,Description,Ref,Credited,Debited,File\n")
    );

    const metadata = buildAccountMetadata(store, account, null, []);
    const dates = metadata.statements.map((statement) => statement.statement_date);

    expect(dates).toEqual(["2024-01", "2024-02"]);
    expect(metadata.statements[0]?.formats).toContain("csv");
    expect(metadata.statements[1]?.formats).toContain("transactions");
  });

  test("stores an annual csv as an annual period", () => {
    tenantRoot = mkdtempSync(join(tmpdir(), "ndb-meta-annual-"));
    const store = new VaultStore({ tenantRoot, encryptAtRest: false, dataKey: null });
    const account = Account.create({
      userId: "user-1",
      accountType: "credit_card",
      bank: "bob",
      variant: "easy",
      openingDate: "2020-01-01",
      accountNumber: "fixture",
      passwords: [],
    });

    store.writeBytes(
      statementRelativePath(account.accountType, account.id, "FY24-2025", "csv"),
      Buffer.from("annual,csv\n")
    );
    store.writeBytes(
      transactionsCsvRelative(account.accountType, account.id, "FY24-2025"),
      Buffer.from("Date,Description,Ref,Credited,Debited,File\n")
    );

    const metadata = buildAccountMetadata(store, account, null, []);
    const statement = metadata.statements.find((item) => item.statement_date === "FY24-2025");

    expect(statement?.granularity).toBe("annual");
    expect(statement?.year_key).toBe("FY24-2025");
    expect(statement?.period_start).toBe("2024-04-01");
    expect(statement?.period_end).toBe("2025-03-31");
    expect(statement?.covered_months?.[0]).toBe("2024-04");
    expect(statement?.covered_months?.at(-1)).toBe("2025-03");
    expect(statement?.formats).toContain("csv");
    expect(statement?.formats).toContain("transactions");
  });

  test("applies OneCard vault txt balances when prepared text has no due", () => {
    tenantRoot = mkdtempSync(join(tmpdir(), "ndb-meta-onecard-txt-"));
    const store = new VaultStore({ tenantRoot, encryptAtRest: false, dataKey: null });
    const account = Account.create({
      userId: "user-1",
      accountType: "credit_card",
      bank: "onecard",
      variant: "default",
      openingDate: "2020-01-01",
      accountNumber: "fixture",
      passwords: [],
    });

    const febTxt = readFixture("onecard", "default", "format4.txt");
    const octTxt = readFixture("onecard", "default", "format5.txt");
    store.writeBytes(
      statementTxtRelative(account.accountType, account.id, "2023-03"),
      Buffer.from(febTxt)
    );
    store.writeBytes(
      statementRelativePath(account.accountType, account.id, "2023-03", "pdf"),
      Buffer.from("%PDF-placeholder-2023-03")
    );
    store.writeBytes(
      statementTxtRelative(account.accountType, account.id, "2024-11"),
      Buffer.from(octTxt)
    );
    store.writeBytes(
      statementRelativePath(account.accountType, account.id, "2024-11", "pdf"),
      Buffer.from("%PDF-placeholder-2024-11")
    );

    const preparedNoDue =
      "OneCard Statement (01 Feb 2023 - 28 Feb 2023)\nSUMMARY\nFull Name\nArjun Malhotra\n";
    const metadata = buildAccountMetadata(store, account, null, [
      {
        period: "2023-03",
        cleanedText: preparedNoDue,
        pdfBytes: Buffer.from("%PDF-prepared-2023-03"),
        sourceCsv: null,
      },
      {
        period: "2024-11",
        cleanedText: "One Credit Card Statement (01 Oct 2024 - 31 Oct 2024)\nSUMMARY\n",
        pdfBytes: Buffer.from("%PDF-prepared-2024-11"),
        sourceCsv: null,
      },
    ]);

    const feb = metadata.statements.find((item) => item.statement_date === "2023-03");
    const oct = metadata.statements.find((item) => item.statement_date === "2024-11");
    expect(feb?.closing_balance).toBe("-4916.33");
    expect(oct?.opening_balance).toBe("-368.45");

    const holeMonths = [
      "2023-03",
      "2023-04",
      "2023-05",
      "2023-06",
      "2023-07",
      "2023-08",
      "2023-09",
      "2023-10",
      "2023-11",
      "2023-12",
      "2024-01",
      "2024-02",
      "2024-03",
      "2024-04",
      "2024-05",
      "2024-06",
      "2024-07",
      "2024-08",
      "2024-09",
    ];
    expect(computeBalanceGaps(metadata.statements)).toEqual(
      holeMonths.map((month) => [month, "mismatched"])
    );
  });
});
