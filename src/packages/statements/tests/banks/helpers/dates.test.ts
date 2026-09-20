import { describe, expect, test } from "bun:test";
import { parseDateString } from "@statements/banks/helpers/dates";

function yearOf(value: string): number {
  const parsed = parseDateString(value);
  expect(parsed).not.toBeNull();
  return parsed?.getFullYear() ?? 0;
}

describe("parseDateString two-digit years", () => {
  test("applies a century instead of storing year 22 or 25", () => {
    expect(yearOf("15-AUG-22")).toBe(2022);
    expect(yearOf("05-APR-25")).toBe(2025);
    expect(yearOf("15/02/25")).toBe(2025);
    expect(yearOf("16-NOV-22")).toBe(2022);
    expect(yearOf("24/07/22")).toBe(2022);
  });

  test("keeps an explicit four-digit year", () => {
    expect(yearOf("15-AUG-2022")).toBe(2022);
    expect(yearOf("02/04/2026")).toBe(2026);
    expect(yearOf("15-02-2025")).toBe(2025);
  });
});
