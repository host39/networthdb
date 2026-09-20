export const VAULT_SLOT_TYPES = ["passphrase", "recovery_phrase", "webauthn_prf"] as const;

export type VaultSlotType = (typeof VAULT_SLOT_TYPES)[number];

export const VAULT_SLOT_TYPE_PASSPHRASE: VaultSlotType = "passphrase";
export const VAULT_SLOT_TYPE_RECOVERY_PHRASE: VaultSlotType = "recovery_phrase";
export const VAULT_SLOT_TYPE_WEBAUTHN_PRF: VaultSlotType = "webauthn_prf";

export const MAX_VAULT_NONCE_LEN = 64;
export const MAX_VAULT_WRAP_BLOB_LEN = 600;
export const MAX_VAULT_WRAP_CT_LEN = 512;
export const MAX_VAULT_SLOT_LABEL = 128;
export const MAX_RECOVERY_PHRASE_SLOTS = 10;

/** 32 random-looking bytes, base64url. Derived in the browser beside the key that wraps the DEK. */
export const VAULT_VERIFIER_PATTERN = /^[A-Za-z0-9_-]{43}$/;

export function isVaultSlotType(slotType: string): slotType is VaultSlotType {
  return (VAULT_SLOT_TYPES as readonly string[]).includes(slotType);
}
