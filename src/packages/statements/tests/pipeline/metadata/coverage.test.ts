import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { getHandler } from "@statements/banks/handlers/index";
import {
  buildPeriodCovered,
  computeBalanceGaps,
} from "@statements/pipeline/stages/metadata/coverage";
import type { StatementMetadata } from "@statements/pipeline/stages/metadata/stored";

const FIXTURES_ROOT = join(import.meta.dir, "..", "..", "fixtures");

function readFixture(...parts: string[]): string {
  return readFileSync(join(FIXTURES_ROOT, ...parts), "utf8");
}

function monthlyStatement(options: {
  statementDate: string;
  opening: string | null;
  closing: string | null;
  periodStart: string;
  periodEnd: string;
}): StatementMetadata {
  return {
    statement_date: options.statementDate,
    formats: ["pdf"],
    opening_balance: options.opening,
    closing_balance: options.closing,
    period_start: options.periodStart,
    period_end: options.periodEnd,
    period_approximate: false,
    granularity: "monthly",
    covered_months: [],
    year_key: null,
    transactions_synced: false,
    transactions_import_id: null,
  };
}

function annualStatement(options: {
  statementDate: string;
  periodStart: string;
  periodEnd: string;
  coveredMonths: string[];
}): StatementMetadata {
  return {
    statement_date: options.statementDate,
    formats: ["pdf"],
    opening_balance: null,
    closing_balance: null,
    period_start: options.periodStart,
    period_end: options.periodEnd,
    period_approximate: false,
    granularity: "annual",
    covered_months: options.coveredMonths,
    year_key: options.statementDate,
    transactions_synced: false,
    transactions_import_id: null,
  };
}

describe("handler balanceGapTolerance", () => {
  test("HDFC handlers override the default to one rupee", () => {
    expect(getHandler("hdfc").balanceGapTolerance()).toBe(1);
    expect(getHandler("hdfc", "swiggy").balanceGapTolerance()).toBe(1);
    expect(getHandler("hdfc", "tata-neu-infinity").balanceGapTolerance()).toBe(1);
  });

  test("other banks keep the default rounding tolerance", () => {
    expect(getHandler("icici").balanceGapTolerance()).toBe(0.21);
  });
});

describe("carried forward statement gaps", () => {
  test("marks the quiet months matched when closing equals the next opening", () => {
    const statements = [
      monthlyStatement({
        statementDate: "2024-01",
        opening: "0.00",
        closing: "-2500.00",
        periodStart: "21-12-2023",
        periodEnd: "20-01-2024",
      }),
      monthlyStatement({
        statementDate: "2024-05",
        opening: "-2500.00",
        closing: "-1600.00",
        periodStart: "21-04-2024",
        periodEnd: "20-05-2024",
      }),
    ];

    expect(computeBalanceGaps(statements)).toEqual([
      ["2024-01", "matched"],
      ["2024-02", "matched"],
      ["2024-03", "matched"],
    ]);
    expect(buildPeriodCovered(statements).gaps).toEqual([
      {
        start: "21-01-2024",
        end: "20-04-2024",
        balances_match: true,
      },
    ]);
  });

  test("IDFC WOW consecutive months with matching carry-forward show no false gap", () => {
    const statements = [
      monthlyStatement({
        statementDate: "2025-10",
        opening: "-4028.93",
        closing: "-4028.93",
        periodStart: "18-09-2025",
        periodEnd: "17-10-2025",
      }),
      monthlyStatement({
        statementDate: "2025-11",
        opening: "-4028.93",
        closing: "-3728.93",
        periodStart: "18-10-2025",
        periodEnd: "17-11-2025",
      }),
    ];
    expect(computeBalanceGaps(statements)).toEqual([]);
    expect(buildPeriodCovered(statements).gaps).toEqual([]);
  });

  test("marks a real balance change as mismatched", () => {
    const statements = [
      monthlyStatement({
        statementDate: "2025-04",
        opening: "-1000.00",
        closing: "-999.00",
        periodStart: "21-03-2025",
        periodEnd: "20-04-2025",
      }),
      monthlyStatement({
        statementDate: "2025-06",
        opening: "5000.00",
        closing: "-99.99",
        periodStart: "21-05-2025",
        periodEnd: "20-06-2025",
      }),
    ];

    expect(computeBalanceGaps(statements)).toEqual([["2025-04", "mismatched"]]);
    expect(buildPeriodCovered(statements).gaps[0]?.balances_match).toBe(false);
  });

  test("OneCard Mar 2023–Sep 2024 hole is mismatched once neighbor balances exist", () => {
    const statements = [
      monthlyStatement({
        statementDate: "2023-03",
        opening: "-7643.33",
        closing: "-4916.33",
        periodStart: "01-02-2023",
        periodEnd: "28-02-2023",
      }),
      monthlyStatement({
        statementDate: "2024-11",
        opening: "-368.45",
        closing: "-368.45",
        periodStart: "01-10-2024",
        periodEnd: "31-10-2024",
      }),
    ];

    const gaps = computeBalanceGaps(statements);
    const months = [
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
    expect(gaps).toEqual(months.map((month) => [month, "mismatched"]));
    expect(buildPeriodCovered(statements).gaps).toEqual([
      {
        start: "01-03-2023",
        end: "30-09-2024",
        balances_match: false,
      },
    ]);
  });

  test("OneCard Jul→Aug carry-forward with matching balances has no discontinuity", () => {
    const statements = [
      monthlyStatement({
        statementDate: "2022-08",
        opening: "0.00",
        closing: "-7994.26",
        periodStart: "17-07-2022",
        periodEnd: "31-07-2022",
      }),
      monthlyStatement({
        statementDate: "2022-09",
        opening: "-7994.26",
        closing: "-4064.58",
        periodStart: "01-08-2022",
        periodEnd: "31-08-2022",
      }),
    ];

    expect(computeBalanceGaps(statements)).toEqual([]);
  });

  test("OneCard fixture text balances paint Jul/Aug continuous and the hole mismatched", () => {
    const handler = getHandler("onecard", "default");
    const jul = readFixture("onecard", "default", "format3.txt");
    const aug = readFixture("onecard", "default", "format6.txt");
    const feb = readFixture("onecard", "default", "format4.txt");
    const oct = readFixture("onecard", "default", "format5.txt");

    const julClose = handler.getClosingBalance(jul);
    const augOpen = handler.getOpeningBalance(aug);
    const febClose = handler.getClosingBalance(feb);
    const octOpen = handler.getOpeningBalance(oct);
    expect(julClose).toBe("-7994.26");
    expect(augOpen).toBe("-7994.26");
    expect(febClose).toBe("-4916.33");
    expect(octOpen).toBe("-368.45");

    expect(
      computeBalanceGaps([
        monthlyStatement({
          statementDate: "2022-08",
          opening: handler.getOpeningBalance(jul),
          closing: julClose,
          periodStart: "17-07-2022",
          periodEnd: "31-07-2022",
        }),
        monthlyStatement({
          statementDate: "2022-09",
          opening: augOpen,
          closing: handler.getClosingBalance(aug),
          periodStart: "01-08-2022",
          periodEnd: "31-08-2022",
        }),
      ])
    ).toEqual([]);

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
    expect(
      computeBalanceGaps([
        monthlyStatement({
          statementDate: "2023-03",
          opening: handler.getOpeningBalance(feb),
          closing: febClose,
          periodStart: "01-02-2023",
          periodEnd: "28-02-2023",
        }),
        monthlyStatement({
          statementDate: "2024-11",
          opening: octOpen,
          closing: handler.getClosingBalance(oct),
          periodStart: "01-10-2024",
          periodEnd: "31-10-2024",
        }),
      ])
    ).toEqual(holeMonths.map((month) => [month, "mismatched"]));
  });

  test("leaves balances_match unset when a neighbor balance is missing", () => {
    const statements = [
      monthlyStatement({
        statementDate: "2024-01",
        opening: "0.00",
        closing: null,
        periodStart: "21-12-2023",
        periodEnd: "20-01-2024",
      }),
      monthlyStatement({
        statementDate: "2024-05",
        opening: "-2500.00",
        closing: "-1600.00",
        periodStart: "21-04-2024",
        periodEnd: "20-05-2024",
      }),
    ];

    expect(computeBalanceGaps(statements)).toEqual([]);
    expect(buildPeriodCovered(statements).gaps[0]?.balances_match).toBeNull();
  });

  test("treats up to one rupee carry-forward slop as continuous when tolerance is 1", () => {
    const statements = [
      monthlyStatement({
        statementDate: "2024-02",
        opening: "0.00",
        closing: "100.00",
        periodStart: "21-01-2024",
        periodEnd: "20-02-2024",
      }),
      monthlyStatement({
        statementDate: "2024-03",
        opening: "99.01",
        closing: "50.00",
        periodStart: "21-02-2024",
        periodEnd: "20-03-2024",
      }),
    ];

    expect(computeBalanceGaps(statements)).toEqual([
      ["2024-01", "discontinuity"],
      ["2024-02", "discontinuity"],
    ]);
    expect(computeBalanceGaps(statements, 1)).toEqual([]);
    expect(buildPeriodCovered(statements).gaps).toEqual([]);
    expect(buildPeriodCovered(statements, 1).gaps).toEqual([]);
  });

  test("treats Tata Neu total-amount-due carry-forward as continuous within HDFC tolerance", () => {
    const parsedCorrectly = [
      monthlyStatement({
        statementDate: "2025-11",
        opening: "0.00",
        closing: "6479.00",
        periodStart: "02-10-2025",
        periodEnd: "01-11-2025",
      }),
      monthlyStatement({
        statementDate: "2025-12",
        opening: "6479.19",
        closing: "0.00",
        periodStart: "02-11-2025",
        periodEnd: "01-12-2025",
      }),
    ];
    expect(computeBalanceGaps(parsedCorrectly, 1)).toEqual([]);
    expect(buildPeriodCovered(parsedCorrectly, 1).gaps).toEqual([]);

    // Equation purchases (6481.19) vs next opening (6479.19) is a ₹2 misparse and must still flag.
    const misreadEquationPurchases = [
      monthlyStatement({
        statementDate: "2025-11",
        opening: "0.00",
        closing: "6481.19",
        periodStart: "02-10-2025",
        periodEnd: "01-11-2025",
      }),
      monthlyStatement({
        statementDate: "2025-12",
        opening: "6479.19",
        closing: "0.00",
        periodStart: "02-11-2025",
        periodEnd: "01-12-2025",
      }),
    ];
    expect(computeBalanceGaps(misreadEquationPurchases, 1)).toEqual([
      ["2025-10", "discontinuity"],
      ["2025-11", "discontinuity"],
    ]);
  });

  test("treats quiet months within one rupee as matched when tolerance is 1", () => {
    const statements = [
      monthlyStatement({
        statementDate: "2024-01",
        opening: "0.00",
        closing: "100.00",
        periodStart: "21-12-2023",
        periodEnd: "20-01-2024",
      }),
      monthlyStatement({
        statementDate: "2024-05",
        opening: "99.01",
        closing: "50.00",
        periodStart: "21-04-2024",
        periodEnd: "20-05-2024",
      }),
    ];

    expect(computeBalanceGaps(statements)).toEqual([
      ["2024-01", "mismatched"],
      ["2024-02", "mismatched"],
      ["2024-03", "mismatched"],
    ]);
    expect(computeBalanceGaps(statements, 1)).toEqual([
      ["2024-01", "matched"],
      ["2024-02", "matched"],
      ["2024-03", "matched"],
    ]);
    expect(buildPeriodCovered(statements).gaps[0]?.balances_match).toBe(false);
    expect(buildPeriodCovered(statements, 1).gaps[0]?.balances_match).toBe(true);
  });

  test("uses monthly neighbors when an annual with null balances abuts the gap", () => {
    const statements = [
      monthlyStatement({
        statementDate: "2024-01",
        opening: "0.00",
        closing: "-3047.00",
        periodStart: "21-12-2023",
        periodEnd: "20-01-2024",
      }),
      annualStatement({
        statementDate: "FY24-2025",
        periodStart: "01-04-2024",
        periodEnd: "31-03-2025",
        coveredMonths: [
          "2024-04",
          "2024-05",
          "2024-06",
          "2024-07",
          "2024-08",
          "2024-09",
          "2024-10",
          "2024-11",
          "2024-12",
          "2025-01",
          "2025-02",
          "2025-03",
        ],
      }),
      monthlyStatement({
        statementDate: "2024-05",
        opening: "-3047.00",
        closing: "-1634.58",
        periodStart: "21-04-2024",
        periodEnd: "20-05-2024",
      }),
    ];

    expect(buildPeriodCovered(statements).gaps).toEqual([
      {
        start: "21-01-2024",
        end: "31-03-2024",
        balances_match: true,
      },
    ]);
  });
});
