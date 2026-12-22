import type { SeriesPoint } from "@networthdb/contracts";
import { addDays, monthStart, weekday } from "@web/utils/dates";

/** Adds daily or weekly points up into wider ones. */
export function regroup(series: SeriesPoint[], by: "week" | "month"): SeriesPoint[] {
  const groups = new Map<string, SeriesPoint>();
  for (const point of series) {
    const start =
      by === "month"
        ? monthStart(point.bucketStart)
        : addDays(point.bucketStart, 1 - weekday(point.bucketStart));
    const group = groups.get(start) ?? { bucketStart: start, income: 0, spend: 0 };
    group.income += point.income;
    group.spend += point.spend;
    groups.set(start, group);
  }
  return [...groups.values()].sort((a, b) => a.bucketStart.localeCompare(b.bucketStart));
}
