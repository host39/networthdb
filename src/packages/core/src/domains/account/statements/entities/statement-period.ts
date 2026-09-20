import { ValidationError } from "@core/shared/errors/domain-error";

export const MONTH_PERIOD_PATTERN = /^\d{4}-(?:0[1-9]|1[0-2])$/;
export const ANNUAL_PERIOD_PATTERN = /^(?:FY\d{2}-\d{4}|\d{4})$/;

// Periods become file names in the statement vault, so nothing but these shapes may pass.
export function parsePeriod(value: string, field: string): string {
  const period = value.trim();
  if (!MONTH_PERIOD_PATTERN.test(period) && !ANNUAL_PERIOD_PATTERN.test(period)) {
    throw new ValidationError("Statement period is invalid.", { field, value });
  }

  return period;
}
