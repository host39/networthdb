import { VAULT_SLOT_TYPES } from "@core/domains/user/vault/constants";
import { detailsResponseSchema } from "@platform/http/envelopes";
import { optionalNonEmptyString, optionalTrimmedString } from "@platform/schema/fields";
import { z } from "zod";

export const vaultSlotDataSchema = z.object({
  id: z.string().uuid(),
  slotType: z.string(),
  salt: z.string(),
  wrapBlob: z.string(),
  credentialId: z.string().nullable(),
  label: z.string(),
});

const FORBIDDEN_VAULT_SECRET_KEYS = new Set([
  "phrase",
  "mnemonic",
  "recovery_phrase",
  "recovery_phrase_secret",
]);

function rejectForbiddenVaultSecrets(body: Record<string, unknown>, ctx: z.RefinementCtx): void {
  for (const key of Object.keys(body)) {
    if (FORBIDDEN_VAULT_SECRET_KEYS.has(key)) {
      ctx.addIssue({
        code: "custom",
        message: "Recovery secrets must not be sent as plaintext.",
        path: [key],
      });
    }
  }
}

function rejectUnknownKeys(
  body: Record<string, unknown>,
  allowedKeys: ReadonlySet<string>,
  ctx: z.RefinementCtx
): void {
  for (const key of Object.keys(body)) {
    if (allowedKeys.has(key) || FORBIDDEN_VAULT_SECRET_KEYS.has(key)) {
      continue;
    }
    ctx.addIssue({
      code: "unrecognized_keys",
      keys: [key],
      path: [key],
    });
  }
}

const VAULT_INIT_BODY_KEYS = new Set(["slots", "displayName"]);
const VAULT_ADD_SLOT_BODY_KEYS = new Set([
  "slotType",
  "salt",
  "wrapBlob",
  "label",
  "password",
  "credentialId",
  "verifier",
]);
const VAULT_SLOT_UPDATE_BODY_KEYS = new Set(["salt", "wrapBlob", "password"]);

const slotInputFields = {
  slotType: z.enum(VAULT_SLOT_TYPES, { error: "Vault slot type is invalid." }),
  salt: z.string({ error: "Salt is required." }).min(1, { error: "Salt is required." }),
  wrapBlob: z
    .string({ error: "Wrap blob is required." })
    .min(1, { error: "Wrap blob is required." }),
  label: z.string().optional(),
  password: z.string().optional(),
  credentialId: optionalNonEmptyString(),
  verifier: optionalNonEmptyString(),
};

export const vaultSlotInputSchema = z.object(slotInputFields);

// --- Initialize vault (POST /api/v1/users/me/vault/initialize) ---

export const vaultInitReqSchema = z
  .object({
    slots: z
      .array(vaultSlotInputSchema, { error: "At least one vault slot is required." })
      .min(1, { error: "At least one vault slot is required." }),
    displayName: optionalTrimmedString(),
  })
  .passthrough()
  .superRefine((body, ctx) => {
    rejectForbiddenVaultSecrets(body, ctx);
    rejectUnknownKeys(body, VAULT_INIT_BODY_KEYS, ctx);
  });

export const vaultSlotSchema = detailsResponseSchema(vaultSlotDataSchema);

// --- Add vault slot (POST /api/v1/users/me/vault/slots) ---

export const vaultAddSlotReqSchema = z
  .object(slotInputFields)
  .passthrough()
  .superRefine((body, ctx) => {
    rejectForbiddenVaultSecrets(body, ctx);
    rejectUnknownKeys(body, VAULT_ADD_SLOT_BODY_KEYS, ctx);
  });

const vaultSlotsDataSchema = z.object({
  vaultSlots: z.array(vaultSlotDataSchema),
});

export const vaultSlotsSchema = detailsResponseSchema(vaultSlotsDataSchema);

export const slotIdParamsSchema = z.object({
  slotId: z.string().uuid(),
});

// --- Update vault slot (PATCH /api/v1/users/me/vault/slots/:id) ---

export const vaultSlotUpdateReqSchema = z
  .object({
    salt: slotInputFields.salt,
    wrapBlob: slotInputFields.wrapBlob,
    password: optionalNonEmptyString(),
  })
  .passthrough()
  .superRefine((body, ctx) => {
    rejectForbiddenVaultSecrets(body, ctx);
    rejectUnknownKeys(body, VAULT_SLOT_UPDATE_BODY_KEYS, ctx);
  });

// --- Optional vault password (TOTP begin, recovery generate) ---

export const vaultPasswordReqSchema = z.preprocess(
  (value) => (value === undefined || value === null ? {} : value),
  z.object({
    password: optionalNonEmptyString(),
  })
);
