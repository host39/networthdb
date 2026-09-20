import { log } from "@web/logging";
import type { AccountWritePayload } from "@web/utils/api/routes/accounts/types";
import { ApiError } from "@web/utils/api/types";
import { MIN_ACCOUNT_DATE, maxAccountDateLabel, validateAccountDateInput } from "@web/utils/time";

const MIN_ACCOUNT_DATE_MESSAGE = `Only dates on or after ${MIN_ACCOUNT_DATE} are accepted.`;
const MAX_ACCOUNT_DATE_MESSAGE = `Only dates through ${maxAccountDateLabel()} are accepted.`;
const INVALID_ACCOUNT_DATE_MESSAGE = "Enter a valid calendar date in DD-MM-YYYY format.";

export type AccountFormField =
  | "bank"
  | "variant"
  | "account_number"
  | "passwords"
  | "opening_date"
  | "closing_date"
  | "form";

export type AccountFormFieldErrors = Partial<Record<AccountFormField, string>>;

type AccountFormErrorResult = {
  errors: AccountFormFieldErrors;
  showConsoleHint: boolean;
};

export const ACCOUNT_FORM_CONSOLE_HINT = "Technical details are logged in the browser console.";

const GENERIC_SAVE_ERROR = "Could not save account. Please check the fields below and try again.";

const FIELD_LABELS: Record<AccountFormField, string> = {
  bank: "Bank",
  variant: "Variant",
  account_number: "Account number",
  passwords: "Statement Password(s)",
  opening_date: "Opening date",
  closing_date: "Closing date",
  form: "Account",
};

// The API names the offending field in camelCase; the form keys are snake_case.
const SERVER_FIELDS: Record<string, AccountFormField> = {
  bank: "bank",
  variant: "variant",
  accountNumber: "account_number",
  passwords: "passwords",
  openingDate: "opening_date",
  closingDate: "closing_date",
};

function logAccountFormError(error: unknown): void {
  if (error instanceof ApiError) {
    log("error", "@ndb/web.accounts.form-save.failed", {
      status: error.status,
      kind: error.name,
    });
    return;
  }
  const kind = error instanceof Error ? error.name : "Error";
  log("error", "@ndb/web.accounts.form-save.failed", { kind });
}

function accountDateFieldError(value: string | null | undefined): string | undefined {
  const trimmed = value?.trim() ?? "";
  if (!trimmed) {
    return undefined;
  }
  const result = validateAccountDateInput(trimmed);
  if (result.ok) {
    return undefined;
  }
  if (result.reason === "too_early") {
    return MIN_ACCOUNT_DATE_MESSAGE;
  }
  if (result.reason === "too_late") {
    return MAX_ACCOUNT_DATE_MESSAGE;
  }
  return INVALID_ACCOUNT_DATE_MESSAGE;
}

export function validateRequiredAccountFields(
  form: AccountWritePayload,
  options?: {
    variantsForBank?: Array<{ variant: string | null }>;
  }
): AccountFormFieldErrors {
  const errors: AccountFormFieldErrors = {};
  const variantsForBank = options?.variantsForBank ?? [];

  if (!form.bank.trim()) {
    errors.bank = "Select a bank.";
  } else if (variantsForBank.length > 0) {
    const hasDefaultOption = variantsForBank.some(
      (item) => !item.variant || item.variant.toLowerCase() === "default"
    );
    const onlyDefault = variantsForBank.every(
      (item) => !item.variant || item.variant.toLowerCase() === "default"
    );
    const variantMissing = !form.variant || form.variant.trim() === "";
    if (!onlyDefault && variantMissing && !hasDefaultOption) {
      errors.variant = "Select a variant.";
    }
  }

  if (!form.account_number.trim()) {
    errors.account_number = "Enter the account or card number.";
  }

  if (!form.opening_date.trim()) {
    errors.opening_date = "Opening date is required.";
  } else {
    const openingDateError = accountDateFieldError(form.opening_date);
    if (openingDateError) {
      errors.opening_date = openingDateError;
    }
  }

  if (form.closing_date?.trim()) {
    const closingDateError = accountDateFieldError(form.closing_date);
    if (closingDateError) {
      errors.closing_date = closingDateError;
    }
  }

  return errors;
}

export function accountFormErrorMessages(errors: AccountFormFieldErrors): string[] {
  return (Object.keys(FIELD_LABELS) as AccountFormField[])
    .filter((field) => errors[field])
    .map((field) => {
      const message = errors[field] ?? "";
      const label = FIELD_LABELS[field];
      if (field === "form" || message.toLowerCase().startsWith(label.toLowerCase())) {
        return message;
      }
      return `${label}: ${message}`;
    });
}

/**
 * Places a failed save on the form: on the field the server named, otherwise on the form as a
 * whole. Server messages are already written for people, so they are shown as they are.
 */
export function toFormErrors(error: unknown): AccountFormErrorResult {
  logAccountFormError(error);
  if (!(error instanceof ApiError)) {
    return { errors: { form: GENERIC_SAVE_ERROR }, showConsoleHint: true };
  }

  const field = SERVER_FIELDS[error.field?.split(".")[0] ?? ""] ?? "form";
  return { errors: { [field]: error.message }, showConsoleHint: false };
}
