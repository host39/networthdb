import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { resolveKeyWithSource } from "@statements/banks/shared/period";
import { PeriodSource } from "@statements/banks/shared/period-source";

const FIXTURES = join(import.meta.dir, "..", "fixtures", "icici", "csv");
const AMAZON = { bank: "icici", variant: "amazon" };

function readFixture(name: string): string {
  return readFileSync(join(FIXTURES, name), "utf8");
}

describe("icici csv periods", () => {
  test("fy22 annual fixture is FY22-2023", () => {
    const [period, source] = resolveKeyWithSource(
      readFixture("annual-fy22-sample.csv"),
      "All Mail__2026-07-12__annual__ICICI6005_1.csv",
      AMAZON
    );
    expect(source).toBe(PeriodSource.Annual);
    expect(period).toBe("FY22-2023");
  });

  test("fy25 annual fixture is FY25-2026", () => {
    const [period, source] = resolveKeyWithSource(
      readFixture("annual-fy25-sample.csv"),
      "All Mail__2026-07-12__annual__CreditCardStatement6005-25-2026.csv",
      AMAZON
    );
    expect(source).toBe(PeriodSource.Annual);
    expect(period).toBe("FY25-2026");
  });

  test("monthly fixture stays a month", () => {
    const [period, source] = resolveKeyWithSource(
      readFixture("monthly-sample.csv"),
      "All Mail__2026-04-13.csv",
      AMAZON
    );
    expect(source).toBe(PeriodSource.FilenameFallback);
    expect(period).toBe("2026-04");
  });
});
