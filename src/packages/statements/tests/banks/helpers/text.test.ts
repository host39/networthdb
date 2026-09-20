import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import {
  hdfcAnnualMatchesAccount,
  statementTextEligible,
  textContainsPresent,
} from "@statements/banks/helpers/text";

const CSB_EDGE = { bank: "csb", variant: "edge" as const };

const NO_ACTIVITY_SUMMARY = [
  "17 AUG 2026 - 16 SEP 2026",
  "SAMPLE CARDHOLDER",
  "Rs. -100.00",
  "17/08/2026 Rs. -100.00",
  "Rs. 0.00",
  "Rs. -100.00",
].join("\n");

const YEAR_END_TEXT = readFileSync(
  join(import.meta.dir, "..", "..", "fixtures", "hdfc", "diners-privilege", "format3.txt"),
  "utf8"
);

describe("textContainsPresent", () => {
  test("matches a masked card when the statement hides the BIN", () => {
    const text = "Card Number: XXXXXXXXXXXX3856\nINDUSIND PLATINUM AURA EDGE";
    expect(textContainsPresent(text, ["4412XXXXXXXX3856"])).toBe(true);
  });

  test("matches a card number split by spaces", () => {
    const text = "Card Number: 4412 XXXX XXXX 3856";
    expect(textContainsPresent(text, ["4412XXXXXXXX3856"])).toBe(true);
  });

  test("does not treat a short digit token as a masked card", () => {
    const text = "Rupay Transactions for this card are on the next page";
    expect(textContainsPresent(text, ["2102"])).toBe(false);
  });

  test("waives a last-4 marker for CSB Edge when there is no transaction page", () => {
    expect(textContainsPresent(NO_ACTIVITY_SUMMARY, ["2102"], CSB_EDGE)).toBe(true);
    expect(statementTextEligible(NO_ACTIVITY_SUMMARY, ["2102"], [], false, CSB_EDGE)).toBe(true);
  });

  test("still requires the last-4 when a transaction heading names another card", () => {
    const text = `${NO_ACTIVITY_SUMMARY}\nRupay Transactions - 9999`;
    expect(textContainsPresent(text, ["2102"], CSB_EDGE)).toBe(false);
    expect(statementTextEligible(text, ["2102"], [], false, CSB_EDGE)).toBe(false);
  });

  test("matches last-4 from the transaction heading when present", () => {
    const text = `${NO_ACTIVITY_SUMMARY}\nRupay Transactions - 2102`;
    expect(textContainsPresent(text, ["2102"], CSB_EDGE)).toBe(true);
  });

  test("does not waive last-4 markers for other banks", () => {
    expect(
      textContainsPresent(NO_ACTIVITY_SUMMARY, ["2102"], { bank: "hdfc", variant: "edge" })
    ).toBe(false);
  });

  test("assigns an HDFC year-end PDF by account number last four", () => {
    const diners = {
      bank: "hdfc",
      variant: "diners-privilege",
      accountNumber: "361010XXXX3847",
    };
    const other = {
      bank: "hdfc",
      variant: "swiggy",
      accountNumber: "526873XXXX3850",
    };
    expect(hdfcAnnualMatchesAccount(YEAR_END_TEXT, diners)).toBe(true);
    expect(hdfcAnnualMatchesAccount(YEAR_END_TEXT, other)).toBe(false);
    expect(statementTextEligible(YEAR_END_TEXT, ["MONTHLY ONLY"], [], false, diners)).toBe(true);
    expect(statementTextEligible(YEAR_END_TEXT, [], [], false, other)).toBe(false);
  });
});
