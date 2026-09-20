import { IciciStatementParser } from "@statements/banks/institutions/icici/shared/parser";
import { PeriodSource } from "@statements/banks/shared/period-source";
import { toFyKey } from "@statements/period/statement-period";
import { format } from "date-fns";

const ANNUAL_MONTH_THRESHOLD = 3;

function monthKey(date: Date): string {
  return format(date, "yyyy-MM");
}

export function resolveIciciCsvPeriod(csvText: string, filename: string): [string, PeriodSource] {
  const markedAnnual = filename.toLowerCase().includes("__annual");
  const rows = IciciStatementParser.parse(csvText, filename);
  if (rows.length === 0) {
    return ["unknown-month", PeriodSource.Unknown];
  }

  const dates = [...rows.map((row) => row.date)].sort(
    (left, right) => left.getTime() - right.getTime()
  );
  const months = new Set(dates.map((date) => monthKey(date)));
  if (!markedAnnual && months.size < ANNUAL_MONTH_THRESHOLD) {
    return ["unknown-month", PeriodSource.Unknown];
  }

  const first = dates[0];
  const last = dates[dates.length - 1];
  if (!first || !last) {
    return ["unknown-month", PeriodSource.Unknown];
  }

  return [toFyKey(format(first, "yyyy-MM-dd"), format(last, "yyyy-MM-dd")), PeriodSource.Annual];
}
