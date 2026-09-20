import { addDays, format, isAfter, isBefore } from "date-fns";
import { z } from "zod";

export const ISO_DATE_PATTERN = /^\d{4}-\d{2}-\d{2}$/;

export function validateIsoDateString(value: string): string {
  const trimmed = value.trim();
  if (!ISO_DATE_PATTERN.test(trimmed)) {
    throw new Error("platform.date.invalid.format");
  }

  return trimmed;
}

export function toLocalDate(iso: string): Date {
  const normalized = validateIsoDateString(iso);
  const [year, month, day] = normalized.split("-").map(Number);
  const y = year ?? 0;
  const m = (month ?? 1) - 1;
  const d = day ?? 1;
  // `new Date(year, …)` maps years 0–99 to 1900+year, so year 22 becomes 1922
  // and the calendar check throws even though 16 Nov 0022 is a real day.
  const date = new Date(0);
  date.setFullYear(y, m, d);
  date.setHours(0, 0, 0, 0);
  if (date.getFullYear() !== y || date.getMonth() !== m || date.getDate() !== d) {
    throw new Error(`platform.date.invalid.calendar ${normalized}`);
  }

  return date;
}

export function formatIsoDateString(date: Date): string {
  return format(date, "yyyy-MM-dd");
}

export function compareIsoDateStrings(left: string, right: string): number {
  const a = toLocalDate(left);
  const b = toLocalDate(right);
  if (isBefore(a, b)) {
    return -1;
  }
  if (isAfter(a, b)) {
    return 1;
  }
  return 0;
}

export function addIsoCalendarDays(iso: string, days: number): string {
  return formatIsoDateString(addDays(toLocalDate(iso), days));
}

export function isoDateFieldSchema(message: string) {
  return z
    .string()
    .refine(
      (value) => {
        try {
          validateIsoDateString(value);
          return true;
        } catch {
          return false;
        }
      },
      { error: message }
    )
    .transform((value) => validateIsoDateString(value));
}
