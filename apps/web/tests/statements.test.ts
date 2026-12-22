import type { Statement, StatementOverview } from "@networthdb/contracts";
import { expect, test } from "@rstest/core";
import { calendarMonths, lastMonths, periodName, yearLabel } from "@web/utils/statements";

function statement(period: string, from: string, to: string): Statement {
  return {
    id: period,
    period,
    from,
    to,
    approximate: false,
    openingBalance: null,
    closingBalance: null,
    transactionsSynced: true,
    importId: null,
    files: [],
  };
}

const months = (year: number) =>
  Array.from({ length: 12 }, (_, month) => `${year}-${String(month + 1).padStart(2, "0")}-01`);

const overview: StatementOverview = {
  from: "2025-11-10",
  to: "2026-08-15",
  layout: "calendar",
  years: [
    { year: "2026", months: months(2026) },
    { year: "2025", months: months(2025) },
  ],
  statements: [
    statement("2025", "2025-01-01", "2025-12-31"),
    statement("2025-12", "2025-12-01", "2025-12-31"),
    statement("2026-01", "2026-01-01", "2026-01-31"),
    statement("2026-04", "2026-04-01", "2026-04-30"),
    statement("2026-05", "2026-05-01", "2026-05-31"),
  ],
  segments: [],
  gaps: [],
  coveredMonths: [],
  balanceGaps: [
    { month: "2026-02-01", status: "matched" },
    { month: "2026-03-01", status: "mismatched" },
    { month: "2026-04-01", status: "discontinuity" },
  ],
};

test("every month of the calendar has a status", () => {
  const status = new Map(calendarMonths(overview).map((state) => [state.month, state.status]));
  const expected = {
    "2025-10-01": "annual",
    "2025-11-01": "annual",
    // A monthly statement wins over the annual one.
    "2025-12-01": "present",
    "2026-01-01": "present",
    "2026-02-01": "quiet",
    "2026-03-01": "missing",
    "2026-04-01": "mismatch",
    "2026-05-01": "present",
    "2026-07-01": "missing",
    // The month has not ended.
    "2026-08-01": "not_due",
  };
  for (const [month, wanted] of Object.entries(expected)) {
    expect([month, status.get(month)]).toEqual([month, wanted]);
  }
});

test("the strip ends with the current month and has twelve bars at most", () => {
  const last = lastMonths(overview);
  expect(last.at(-1)?.month).toBe("2026-08-01");
  expect(last).toHaveLength(12);
});

test("years are named as people say them", () => {
  expect(yearLabel("FY26-2027")).toBe("FY 2026–27");
  expect(yearLabel("2026")).toBe("2026");
  expect(periodName("2026-03")).toBe("March 2026");
  expect(periodName("FY26-2027")).toBe("FY 2026–27");
});
