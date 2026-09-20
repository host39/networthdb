import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { IndusindStatementParser } from "@statements/banks/institutions/indusind/shared/parser";

const FIXTURES_ROOT = join(import.meta.dir, "..", "..", "fixtures");

function readIndusindFixture(...parts: string[]): string {
  return readFileSync(join(FIXTURES_ROOT, "indusind", ...parts), "utf8");
}

describe("indusind transaction lines", () => {
  test("amex-epay strips trailing reward points from descriptions", () => {
    const text = readIndusindFixture("amex-epay", "format1.txt");
    const rows = IndusindStatementParser.parse(text, "2022-02.pdf");
    expect(rows.length).toBeGreaterThanOrEqual(2);
    for (const row of rows) {
      expect(row.description).not.toMatch(/\s\d{1,7}$/);
    }
    expect(rows.map((row) => row.description)).toEqual([
      "REGISTRATION OFFICE FEE 356 GOVT SERVICES",
      "DOCUMENT PROCESSING CHARGE 356 GOVT SERVICES",
    ]);
  });

  test("auraedge strips trailing zero points from payment lines", () => {
    const text = readIndusindFixture("auraedge", "format1.txt");
    const rows = IndusindStatementParser.parse(text, "2021-02.pdf");
    const payment = rows.find((row) => row.description.includes("SWIFTPAY"));
    expect(payment?.description).toBe("SWIFTPAY PAYMENT");
    expect(payment?.credited).toBe("760.00");
  });

  test("auraedge strips non-zero trailing reward points", () => {
    const text = readIndusindFixture("auraedge", "format3.txt");
    const rows = IndusindStatementParser.parse(text, "2025-08.pdf");
    const donation = rows.find((row) => row.description.includes("SAMPLE DONATION"));
    expect(donation?.description).toBe("SAMPLE DONATION SAMPLE.ORG US MISCELLANEOUS");
    expect(donation?.debited).toBe("300.00");
  });

  test("amex-epay keeps purchase amount when Total Outstanding shares the line", () => {
    const rows = IndusindStatementParser.parse(
      [
        "10/10/2026 PAYU*SWIGGY LIMITED 356 GROCERY & 0 570.00 DR 7,570.00 DR",
        "13/10/2026 RAZORPAY*THE WHOLE TRUTH 356 GROCERY & 0 7,060.00 DR",
        "10/10/2026 PAYU*SWIGGY LIMITED 356 GROCERY & 0 50.00 CR",
      ].join("\n"),
      "2026-10.pdf"
    );
    expect(rows.map((row) => `${row.debited}/${row.credited}`)).toEqual([
      "570.00/0.00",
      "7060.00/0.00",
      "0.00/50.00",
    ]);
    expect(rows[0]?.description).toBe("PAYU*SWIGGY LIMITED 356 GROCERY &");
  });
});
