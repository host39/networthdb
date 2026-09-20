import { describe, expect, test } from "bun:test";
import { buildFiscalYearSections, monthKeysBetween, toFiscalYearKey } from "@core/shared/calendar";

describe("monthKeysBetween", () => {
  test("returns inclusive month keys between two dates", () => {
    expect(monthKeysBetween(new Date(2023, 3, 1), new Date(2023, 5, 30))).toEqual([
      "2023-04",
      "2023-05",
      "2023-06",
    ]);
  });

  test("returns single month when start and end are in the same month", () => {
    expect(monthKeysBetween(new Date(2024, 0, 5), new Date(2024, 0, 20))).toEqual(["2024-01"]);
  });

  test("returns empty array when start is after end", () => {
    expect(monthKeysBetween(new Date(2024, 5, 1), new Date(2024, 3, 1))).toEqual([]);
  });
});

describe("toFiscalYearKey", () => {
  test("maps Jan–Mar to the FY ending that calendar year", () => {
    expect(toFiscalYearKey("2024-01")).toBe("FY23-2024");
    expect(toFiscalYearKey("2024-03")).toBe("FY23-2024");
  });

  test("maps Apr–Dec to the FY starting that calendar year", () => {
    expect(toFiscalYearKey("2024-04")).toBe("FY24-2025");
    expect(toFiscalYearKey("2024-12")).toBe("FY24-2025");
  });
});

describe("buildFiscalYearSections", () => {
  test("groups months into Apr–Mar financial years", () => {
    const sections = buildFiscalYearSections("2024-04-01", "2025-03-31");
    expect(sections).toHaveLength(1);
    expect(sections[0]?.yearKey).toBe("FY24-2025");
    expect(sections[0]?.label).toBe("FY24-2025");
    expect(sections[0]?.months.map((cell) => cell.monthKey)).toEqual([
      "2024-04",
      "2024-05",
      "2024-06",
      "2024-07",
      "2024-08",
      "2024-09",
      "2024-10",
      "2024-11",
      "2024-12",
      "2025-01",
      "2025-02",
      "2025-03",
    ]);
  });

  test("splits a range that crosses the April boundary into two FYs", () => {
    const sections = buildFiscalYearSections("2024-01-15", "2024-06-30");
    expect(sections.map((section) => section.yearKey)).toEqual(["FY23-2024", "FY24-2025"]);
    expect(sections[0]?.months.map((cell) => cell.monthKey)).toEqual([
      "2024-01",
      "2024-02",
      "2024-03",
    ]);
    expect(sections[1]?.months.map((cell) => cell.monthKey)).toEqual([
      "2024-04",
      "2024-05",
      "2024-06",
    ]);
  });

  test("returns a partial first and last FY within the account range", () => {
    const sections = buildFiscalYearSections("2023-11-01", "2025-05-15");
    expect(sections.map((section) => section.yearKey)).toEqual([
      "FY23-2024",
      "FY24-2025",
      "FY25-2026",
    ]);
    expect(sections[0]?.months[0]?.monthKey).toBe("2023-11");
    expect(sections[2]?.months.at(-1)?.monthKey).toBe("2025-05");
  });

  test("returns empty when start is after end", () => {
    expect(buildFiscalYearSections("2025-01-01", "2024-01-01")).toEqual([]);
  });
});
