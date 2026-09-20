import { describe, expect, test } from "bun:test";
import { Account } from "@core/domains/account/entities/account";
import { PeriodSource } from "@statements/banks/shared/period-source";
import { selectKeeper } from "@statements/pipeline/stages/cleanup/keeper";

describe("selectKeeper", () => {
  test("keeps one copy when two reissues share the email date and period", () => {
    const earlier = "/vault/All Mail__2026-08-24 (6).pdf";
    const later = "/vault/All Mail__2026-08-24 (7).pdf";
    const text = "CARD Statement period : January 13, 2023 to February 12, 2023";
    const account = Account.create({
      userId: "user-1",
      accountType: "credit_card",
      bank: "icici",
      variant: "amazon",
      openingDate: "2020-01-01",
      accountNumber: "fixture",
      passwords: [],
      statement: { textContains: ["CARD"], textNotContains: [] },
    });

    const [keeper, ambiguous] = selectKeeper(
      [earlier, later],
      account,
      new Map([
        [earlier, text],
        [later, text],
      ]),
      new Map([
        [earlier, PeriodSource.ContentDate],
        [later, PeriodSource.ContentDate],
      ]),
      new Map([
        [earlier, "hash-6"],
        [later, "hash-7"],
      ]),
      ["CARD"],
      []
    );

    expect(ambiguous).toEqual([]);
    expect(keeper).toBe(later);
  });
});
