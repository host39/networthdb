import { describe, expect, test } from "bun:test";
import type { AnnualStatementAvailability } from "@web/utils/api/routes/accounts/types";
import {
  preferredAnnualKey,
  resolveAnnualForCalendarYear,
  resolveAnnualForYearSection,
  sectionAnnualKey,
} from "@web/utils/api/routes/accounts/types";

function annual(period: string): AnnualStatementAvailability {
  return {
    year_key: period,
    statement_date: period,
    label: `${period} Annual`,
    period_start: period,
    period_end: period,
    formats: ["pdf", "transactions"],
  };
}

describe("resolveAnnualForCalendarYear", () => {
  test("maps calendar 2024 to FY24-2025", () => {
    const byKey = new Map([["FY24-2025", annual("FY24-2025")]]);
    expect(resolveAnnualForCalendarYear("2024", byKey)?.year_key).toBe("FY24-2025");
  });

  test("prefers the FY that starts in April when both overlap", () => {
    const byKey = new Map([
      ["FY24-2025", annual("FY24-2025")],
      ["FY25-2026", annual("FY25-2026")],
    ]);
    expect(resolveAnnualForCalendarYear("2025", byKey)?.year_key).toBe("FY25-2026");
  });

  test("falls back to the FY ending in March of that calendar year", () => {
    const byKey = new Map([["FY24-2025", annual("FY24-2025")]]);
    expect(resolveAnnualForCalendarYear("2025", byKey)?.year_key).toBe("FY24-2025");
  });

  test("returns undefined when no overlapping annual exists", () => {
    const byKey = new Map([["FY24-2025", annual("FY24-2025")]]);
    expect(resolveAnnualForCalendarYear("2023", byKey)).toBeUndefined();
  });

  test("preferred upload key is the April-start FY for a calendar year", () => {
    expect(preferredAnnualKey("2024")).toBe("FY24-2025");
    expect(preferredAnnualKey("2025")).toBe("FY25-2026");
  });
});

describe("resolveAnnualForYearSection", () => {
  test("fiscal layout uses direct yearKey lookup", () => {
    const byKey = new Map([
      ["FY24-2025", annual("FY24-2025")],
      ["FY25-2026", annual("FY25-2026")],
    ]);
    expect(resolveAnnualForYearSection("FY25-2026", "fiscal_year", byKey)?.year_key).toBe(
      "FY25-2026"
    );
    expect(resolveAnnualForYearSection("FY26-2027", "fiscal_year", byKey)).toBeUndefined();
  });

  test("calendar layout still maps onto overlapping FY annuals", () => {
    const byKey = new Map([["FY25-2026", annual("FY25-2026")]]);
    expect(resolveAnnualForYearSection("2025", "calendar_year", byKey)?.year_key).toBe("FY25-2026");
  });

  test("preferred upload key for fiscal section is the section yearKey", () => {
    expect(sectionAnnualKey("FY25-2026", "fiscal_year")).toBe("FY25-2026");
    expect(sectionAnnualKey("2025", "calendar_year")).toBe("FY25-2026");
  });
});
