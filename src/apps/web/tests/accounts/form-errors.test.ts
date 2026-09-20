import { describe, expect, test } from "bun:test";
import {
  accountFormErrorMessages,
  toFormErrors,
} from "@web/routes/accounts/_parts/form/validation";
import { ApiError } from "@web/utils/api/types";

describe("account form server errors", () => {
  test("an error is placed on the field the server named", () => {
    const result = toFormErrors(
      new ApiError(400, "Account number is too long.", "VALIDATION_ERROR", "accountNumber")
    );

    expect(result.errors).toEqual({ account_number: "Account number is too long." });
    expect(accountFormErrorMessages(result.errors)).toEqual(["Account number is too long."]);
  });

  test("an error without a known field is shown for the whole form", () => {
    const conflict = toFormErrors(new ApiError(409, "Account id is already taken.", "CONFLICT"));
    const unknown = toFormErrors(new ApiError(400, "Not allowed.", "VALIDATION_ERROR", "owner"));

    expect(conflict.errors).toEqual({ form: "Account id is already taken." });
    expect(unknown.errors).toEqual({ form: "Not allowed." });
  });

  test("an unexpected failure gets a generic message and points to the console", () => {
    const result = toFormErrors(new TypeError("boom"));

    expect(result.showConsoleHint).toBe(true);
    expect(result.errors.form).not.toContain("boom");
  });
});
