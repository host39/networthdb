import { describe, expect, test } from "bun:test";
import {
  annualCsvDownloadFormat,
  annualFormatIsViewable,
  monthCsvDownloadFormat,
  monthCsvIsViewable,
  monthFormatIsAvailable,
} from "@web/routes/accounts/statements/_parts/calendar/helpers";

describe("formatAvailability", () => {
  test("csv chip is viewable when only parsed transactions exist", () => {
    const availability = {
      month: "2023-12",
      statement_date: "2024-01",
      formats: ["pdf", "transactions"],
    };
    expect(monthCsvIsViewable(availability)).toBe(true);
    expect(monthCsvDownloadFormat(availability)).toBe("transactions");
    expect(monthFormatIsAvailable(availability, "csv")).toBe(false);
  });

  test("prefers bank csv over transactions when both exist", () => {
    const availability = {
      month: "2023-12",
      statement_date: "2024-01",
      formats: ["pdf", "csv", "transactions"],
    };
    expect(monthCsvDownloadFormat(availability)).toBe("csv");
  });

  test("annual csv chip is viewable when only transactions exist", () => {
    const annual = {
      formats: ["pdf", "transactions"],
    };
    expect(annualFormatIsViewable(annual, "csv")).toBe(true);
    expect(annualCsvDownloadFormat(annual)).toBe("transactions");
    expect(annualFormatIsViewable(annual, "pdf")).toBe(true);
  });

  test("annual prefers bank csv over transactions when both exist", () => {
    const annual = {
      formats: ["pdf", "csv", "transactions"],
    };
    expect(annualCsvDownloadFormat(annual)).toBe("csv");
  });
});
