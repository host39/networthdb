import {
  addDays,
  financialYearStart,
  monthEnd,
  monthStart,
  today,
  weekday,
} from "@web/utils/dates";
import { z } from "zod";

/** The date range Home and every ledger share. */
export const PRESETS = [
  { id: "everything", label: "Everything" },
  { id: "today", label: "Today" },
  { id: "this_week", label: "This Week" },
  { id: "this_month", label: "This Month" },
  { id: "previous_month", label: "Previous Month" },
  { id: "this_year", label: "This Year" },
  { id: "this_financial_year", label: "This Financial Year" },
] as const;

export type Preset = (typeof PRESETS)[number]["id"];

const day = z.string().regex(/^\d{4}-\d{2}-\d{2}$/);

export const periodSchema = z.union([
  z.object({ preset: z.enum(PRESETS.map((preset) => preset.id)) }),
  z.object({ preset: z.literal("custom"), from: day, to: day }),
]);

export type Period = z.output<typeof periodSchema>;
/** Without dates for everything. */
export type Range = { from?: string; to?: string };

export const DEFAULT_PERIOD: Period = { preset: "this_financial_year" };

export function periodRange(period: Period, on = today()): Range {
  switch (period.preset) {
    case "everything":
      return {};
    case "today":
      return { from: on, to: on };
    case "this_week":
      return { from: addDays(on, 1 - weekday(on)), to: on };
    case "this_month":
      return { from: monthStart(on), to: on };
    case "previous_month":
      return { from: monthStart(on, -1), to: monthEnd(monthStart(on, -1)) };
    case "this_year":
      return { from: `${on.slice(0, 4)}-01-01`, to: on };
    case "this_financial_year":
      return { from: financialYearStart(on), to: on };
    case "custom":
      return { from: period.from, to: period.to };
  }
}

export function periodLabel(period: Period): string {
  return PRESETS.find((preset) => preset.id === period.preset)?.label ?? "Custom Range";
}
