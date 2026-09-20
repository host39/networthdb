import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { YesStatementParser } from "@statements/banks/institutions/yes/shared/parser";

const FIXTURES_ROOT = join(import.meta.dir, "..", "..", "fixtures");

describe("yes transaction lines", () => {
  test("skips statement-period credit-limit overview rows", () => {
    const text = readFileSync(join(FIXTURES_ROOT, "yes", "ace", "format1.txt"), "utf8");
    const rows = YesStatementParser.parse(text, "2021-02.pdf");
    expect(rows).toHaveLength(0);
  });

  test("parses payment lines that end with Cr", () => {
    const text = [
      "Statement Details",
      "Date  Transaction Details                    Merchant Category Amount (Rs.)",
      "17/03/2021 PAYMENT RECEIVED BBPS - Ref No: 09999999980317000950039 2,065.08 Cr",
    ].join("\n");

    const rows = YesStatementParser.parse(text, "2021-03.pdf");
    expect(rows).toHaveLength(1);
    expect(rows[0]?.credited).toBe("2065.08");
    expect(rows[0]?.debited).toBe("0.00");
    expect(rows[0]?.description).toContain("PAYMENT RECEIVED BBPS");
  });
});
