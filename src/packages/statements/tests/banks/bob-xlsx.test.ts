import { describe, expect, test } from "bun:test";
import { Account } from "@core/domains/account/entities/account";
import { getHandler } from "@statements/banks/handlers/index";
import { describeBobSourceMismatch } from "@statements/banks/institutions/bob/shared/compare";
import { BobStatementParser } from "@statements/banks/institutions/bob/shared/parser";
import { bobXlsxToStatementText } from "@statements/banks/institutions/bob/shared/xlsx";
import { resolvePeriodKeyWithSource } from "@statements/banks/shared/period";
import { decryptSpreadsheet } from "@statements/ingest/xlsx/office-crypto";
import { isAnnualPeriod } from "@statements/period/statement-period";
import { buildBobWorkbook } from "@tests/statements/helpers/bob-xlsx";
import { encryptSpreadsheet } from "@tests/statements/helpers/office-crypto-encrypt";

const PASSWORD = "workbook";

function account() {
  return Account.create({
    userId: "user-1",
    accountType: "credit_card",
    bank: "bob",
    variant: "default",
    openingDate: "2020-01-01",
    accountNumber: "fixture",
    passwords: [PASSWORD],
  });
}

describe("bob excel statements", () => {
  test("decrypts an agile workbook back to the original bytes", async () => {
    const plain = Buffer.from("PK\u0003\u0004statement-bytes");
    const encrypted = encryptSpreadsheet(plain, PASSWORD, 1000);
    const decrypted = await decryptSpreadsheet(encrypted, [PASSWORD]);
    expect(decrypted.equals(plain)).toBe(true);
    await expect(decryptSpreadsheet(encrypted, ["wrong"])).rejects.toThrow(/spreadsheet/i);
  });

  test("reads a March 2026 workbook into the existing statement parser", async () => {
    const workbook = await buildBobWorkbook();
    const encrypted = encryptSpreadsheet(workbook, PASSWORD, 1000);
    const text = await bobXlsxToStatementText(
      await decryptSpreadsheet(encrypted, [PASSWORD]),
      "CC_STMT.XLSX"
    );
    const handler = getHandler("bob", "default");
    const [period] = resolvePeriodKeyWithSource(text, "statement.csv", account());
    const rows = BobStatementParser.parse(text, "2026-03.csv");

    expect(text).toContain("EASY");
    expect(text).toContain("Card No: 356132XXXXXX3859");
    expect(text).not.toContain("Tax Invoice");
    expect(text).toContain("Transaction Details");
    expect(text).toContain("Statement Date : 16/03/2026");
    expect(text).toContain("17 Feb, 2026 to 16 Mar, 2026");
    expect(period).toBe("2026-03");
    expect(handler.getOpeningBalance(text)).toBe("234.00");
    expect(handler.getClosingBalance(text)).toBe("0.00");
    expect(rows.map((row) => row.description).sort()).toEqual(["BBPS-PAYMENT", "UPI-ZOMATO"]);
    expect(rows.find((row) => row.description === "BBPS-PAYMENT")?.credited).toBe("234.00");
    expect(rows.find((row) => row.description === "BBPS-PAYMENT")?.refNo).toBeNull();
  });

  test("a November email staging name still resolves the March workbook to 2026-03", async () => {
    const text = await bobXlsxToStatementText(await buildBobWorkbook(), "All Mail__2026-11-07.csv");
    const [period] = resolvePeriodKeyWithSource(text, "All Mail__2026-11-07.csv", account());
    expect(text).toContain("Card No: 356132XXXXXX3859");
    expect(text).toContain("Statement Date : 16/03/2026");
    expect(period).toBe("2026-03");
  });

  test("an annual workbook is stored as an annual period", async () => {
    const text = await bobXlsxToStatementText(await buildBobWorkbook("ANNUAL_2026"), "stmt.xlsx");
    const named = await bobXlsxToStatementText(await buildBobWorkbook(), "2026-11-07__annual.xlsx");
    const [period] = resolvePeriodKeyWithSource(text, "stmt.csv", account());
    expect(text.startsWith("Annual Statement : yes")).toBe(true);
    expect(named.startsWith("Annual Statement : yes")).toBe(true);
    expect(isAnnualPeriod(period)).toBe(true);
    expect(period).not.toBe("2026-03");
  });

  test("same-month extracts agree without a warning and a mismatch names the difference", () => {
    const shared = [
      "Statement Date : 16/03/2026",
      "Statement Period : 17 Feb, 2026 to 16 Mar, 2026",
      "Purchases/Debits",
      "234.00 234.00 0.00 0.00",
      "18/02/2026 BBPS-PAYMENT INR 234.00 234.00 CR",
    ].join("\n");
    const pdf = shared.replace("BBPS-PAYMENT", "UPI-ZOMATO");
    const bob = account();
    expect(describeBobSourceMismatch("2026-03", shared, shared, bob)).toBeNull();
    const mismatch = describeBobSourceMismatch("2026-03", pdf, shared, bob);
    expect(mismatch).toContain("2026-03");
    expect(mismatch).toContain("UPI-ZOMATO");
    expect(mismatch).toContain("BBPS-PAYMENT");
  });
});
