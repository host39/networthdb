import type { Statement, StatementOverview } from "@networthdb/contracts";
import { ApiError } from "@web/api/client";
import { longMonth, monthEnd } from "@web/utils/dates";

export type MonthStatus =
  "present" | "annual" | "mismatch" | "missing" | "quiet" | "not_due" | "outside";

export type MonthState = { month: string; status: MonthStatus; statement?: Statement };

/** Monthly statements win over the annual one that covers the same month. */
export function statementOf(overview: StatementOverview, month: string): Statement | undefined {
  const covering = overview.statements.filter(
    (statement) =>
      statement.from <= monthEnd(month) &&
      statement.to >= month &&
      (statement.annualMonths?.includes(month) ?? true)
  );
  return covering.find((statement) => !isAnnual(statement)) ?? covering[0];
}

export function isAnnual(statement: Statement): boolean {
  return !/^\d{4}-\d{2}$/.test(statement.period);
}

export function emptyMonths(error: unknown): string[] | undefined {
  if (!(error instanceof ApiError) || error.code !== "STATEMENT_EMPTY_MONTHS") return;
  const months = error.details?.months;
  if (
    Array.isArray(months) &&
    months.length > 0 &&
    months.every(
      (month): month is string => typeof month === "string" && /^\d{4}-\d{2}$/.test(month)
    )
  ) {
    return months;
  }
}

/** What the calendar shows for the month that starts on `month`. */
export function monthState(overview: StatementOverview, month: string): MonthState {
  const statement = statementOf(overview, month);
  const gap = overview.balanceGaps.find((candidate) => candidate.month === month);
  if (statement) {
    const status =
      gap?.status === "discontinuity" ? "mismatch" : isAnnual(statement) ? "annual" : "present";
    return { month, statement, status };
  }
  if (monthEnd(month) < overview.from) return { month, status: "outside" };
  // The statement of a month arrives after it ends.
  if (monthEnd(month) >= overview.to) return { month, status: "not_due" };
  return { month, status: gap?.status === "matched" ? "quiet" : "missing" };
}

export function calendarMonths(overview: StatementOverview): MonthState[] {
  return overview.years
    .flatMap((year) => year.months)
    .sort()
    .map((month) => monthState(overview, month));
}

/** The last twelve months a statement could exist for. */
export function lastMonths(overview: StatementOverview): MonthState[] {
  return calendarMonths(overview)
    .filter((state) => state.status !== "outside" && state.month <= overview.to)
    .slice(-12);
}

/** `FY 2026–27` or `2026`. */
export function yearLabel(year: string): string {
  const fiscal = /^FY(\d{2})-(\d{4})$/.exec(year);
  if (!fiscal) return year;
  return `FY 20${fiscal[1]}–${fiscal[2]?.slice(2)}`;
}

/** `March 2026` for the month `2026-03`, or the year of an annual statement. */
export function periodName(period: string): string {
  return /^\d{4}-\d{2}$/.test(period) ? longMonth(`${period}-01`) : yearLabel(period);
}
