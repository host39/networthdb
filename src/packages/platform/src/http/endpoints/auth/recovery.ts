import { mfaChallengeSchema } from "@platform/http/endpoints/auth/session";
import { vaultSlotDataSchema } from "@platform/http/endpoints/auth/vault";
import { detailsResponseSchema } from "@platform/http/envelopes";
import { optionalNonEmptyString, requiredTrimmedString } from "@platform/schema/fields";
import { z } from "zod";

// --- Password reset begin (POST /api/v1/auth/recovery/password/begin) ---

export const pwResetBeginReqSchema = z.object({
  username: requiredTrimmedString("Username is required."),
  email: requiredTrimmedString("Email is required."),
});

// --- Recovery token lookup (GET advanced context) ---

export const recoveryTokenReqSchema = z.object({
  token: requiredTrimmedString("Token is required."),
});

const advCtxDataSchema = z.object({
  vaultInitialized: z.boolean(),
  vaultSlots: z.array(vaultSlotDataSchema),
  vaultRecoveryMethods: z.array(z.string()),
});

export const advCtxSchema = detailsResponseSchema(advCtxDataSchema);

// --- Password reset complete (POST /api/v1/auth/recovery/password/complete) ---

export const pwResetCompleteReqSchema = z.object({
  token: requiredTrimmedString("Token is required."),
  newPassword: z.string().min(1, { error: "New password is required." }),
  totp: optionalNonEmptyString(),
  recoveryCode: optionalNonEmptyString(),
  webauthnSessionId: optionalNonEmptyString(),
  webauthnResponse: z.record(z.string(), z.unknown()).optional(),
});

// --- Advanced recovery complete (POST /api/v1/auth/recovery/advanced/complete) ---

export const advCompleteReqSchema = z.object({
  token: requiredTrimmedString("Token is required."),
  newPassword: z.string().min(1, { error: "New password is required." }),
  phraseVerifier: optionalNonEmptyString(),
  webauthnSessionId: z.string().uuid().optional(),
  webauthnResponse: z.record(z.string(), z.unknown()).optional(),
});

export const advCompleteSchema = mfaChallengeSchema;
