import { describe, expect, test } from "bun:test";
import { CsbStatementParser } from "@statements/banks/institutions/csb/shared/parser";

describe("csb transaction lines", () => {
  test("imports repayment and spend lines that omit Dr or Cr", () => {
    const text = [
      "17 Jun 26",
      "Repayment - Thank You Rs. 8,004.42",
      "04:09 pm",
      "04 Jul 26 08:",
      "RAVI S Rs. 160.00",
      "46 pm",
      "05 Jul 26  STORE PURCHASE  Rs. 250.00 Dr",
      "End of Transactions",
      "06 Jul 26",
      "IGNORED Rs. 1.00",
    ].join("\n");

    const rows = CsbStatementParser.parse(text, "july.pdf");
    expect(rows).toHaveLength(3);
    expect(rows[0]?.date.getFullYear()).toBe(2026);
    expect(rows[0]?.credited).toBe("8004.42");
    expect(rows[0]?.debited).toBe("0.00");
    expect(rows[1]?.description).toBe("RAVI S");
    expect(rows[1]?.date.getFullYear()).toBe(2026);
    expect(rows[1]?.debited).toBe("160.00");
    expect(rows[1]?.credited).toBe("0.00");
    expect(rows[2]?.debited).toBe("250.00");
  });
});
