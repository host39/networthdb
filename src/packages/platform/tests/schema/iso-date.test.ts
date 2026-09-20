import { describe, expect, test } from "bun:test";
import {
  addIsoCalendarDays,
  compareIsoDateStrings,
  toLocalDate,
  validateIsoDateString,
} from "@platform/schema/iso-date";

describe("iso-date", () => {
  test("validateIsoDateString accepts yyyy-mm-dd", () => {
    expect(validateIsoDateString("2024-01-15")).toBe("2024-01-15");
  });

  test("validateIsoDateString rejects invalid calendar dates", () => {
    expect(() => toLocalDate("2024-02-30")).toThrow("platform.date.invalid.calendar 2024-02-30");
  });

  test("years 0-99 stay in that year instead of 1900 plus the year", () => {
    const parsed = toLocalDate("0022-11-16");
    expect(parsed.getFullYear()).toBe(22);
    expect(parsed.getMonth()).toBe(10);
    expect(parsed.getDate()).toBe(16);
    expect(compareIsoDateStrings("0022-11-16", "2026-11-07")).toBeLessThan(0);
  });

  test("compareIsoDateStrings orders chronologically", () => {
    expect(compareIsoDateStrings("2024-01-01", "2024-02-01")).toBeLessThan(0);
  });

  test("addIsoCalendarDays shifts by days", () => {
    expect(addIsoCalendarDays("2024-01-31", 1)).toBe("2024-02-01");
  });
});
