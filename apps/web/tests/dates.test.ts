import { expect, test } from "@rstest/core";
import { ago, duration, rangeLabel, shortDate } from "@web/utils/dates";
import { type Preset, periodRange } from "@web/utils/period";

const ranges: [Preset, string, string, string][] = [
  ["today", "2026-12-19", "2026-12-19", "2026-12-19"],
  // A Saturday, then a Sunday, which ends its week.
  ["this_week", "2026-12-19", "2026-12-14", "2026-12-19"],
  ["this_week", "2026-12-20", "2026-12-14", "2026-12-20"],
  ["this_month", "2026-12-19", "2026-12-01", "2026-12-19"],
  ["previous_month", "2026-03-31", "2026-02-01", "2026-02-28"],
  ["previous_month", "2026-01-05", "2025-12-01", "2025-12-31"],
  ["this_year", "2026-12-19", "2026-01-01", "2026-12-19"],
  ["this_financial_year", "2026-12-19", "2026-04-01", "2026-12-19"],
  ["this_financial_year", "2027-03-31", "2026-04-01", "2027-03-31"],
];

test("presets give their dates", () => {
  for (const [preset, on, from, to] of ranges) {
    expect([preset, periodRange({ preset }, on)]).toEqual([preset, { from, to }]);
  }
  expect(periodRange({ preset: "everything" })).toEqual({});
});

test("dates are short but never ambiguous", () => {
  expect(shortDate("2026-12-07", "2026")).toBe("07 Dec");
  expect(shortDate("2025-12-07", "2026")).toBe("07 Dec 2025");
  expect(rangeLabel("2026-04-01", "2026-12-19")).toBe("1 Apr – 19 Dec 2026");
  expect(rangeLabel("2025-04-01", "2026-03-31")).toBe("1 Apr 2025 – 31 Mar 2026");
});

test("moments read as time passed", () => {
  const now = Date.parse("2026-12-19T14:00:00Z");
  expect(ago("2026-12-19T13:59:40Z", now)).toBe("just now");
  expect(ago("2026-12-19T12:00:00Z", now)).toBe("2 h ago");
  expect(ago("2026-12-16T12:00:00Z", now)).toBe("3 d ago");
  expect(duration("2026-12-19T13:58:40Z", null, now)).toBe("1 m 20 s");
});
