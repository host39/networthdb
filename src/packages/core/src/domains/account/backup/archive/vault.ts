import { JobExecutionError } from "@core/domains/jobs/embedded/output";
import { isVaultSlotType, type VaultSlotType } from "@core/domains/user/vault/constants";
import { VaultSlot } from "@core/domains/user/vault/entities/vault-slot";

type BackupVaultSlotRow = {
  slot_type: VaultSlotType;
  salt: string;
  wrap_blob: string;
  label: string;
  credential_id: string | null;
  verifier_hash: string | null;
};

type BackupVaultFile = {
  slots: BackupVaultSlotRow[];
};

export function serializeVaultSlots(slots: VaultSlot[]): BackupVaultFile {
  return {
    slots: slots.map((slot) => ({
      slot_type: slot.slotType,
      salt: slot.salt,
      wrap_blob: slot.wrapBlob,
      label: slot.label,
      credential_id: slot.credentialId ? VaultSlot.encodeCredentialId(slot.credentialId) : null,
      verifier_hash: slot.verifierHash,
    })),
  };
}

const INVALID_VAULT_FILE = "Vault file has an invalid entry.";

function parseVaultSlotRow(entry: unknown): BackupVaultSlotRow {
  if (!entry || typeof entry !== "object" || Array.isArray(entry)) {
    throw new JobExecutionError(INVALID_VAULT_FILE);
  }
  const row = entry as Record<string, unknown>;
  const slotType = typeof row.slot_type === "string" ? row.slot_type : "";
  if (
    !isVaultSlotType(slotType) ||
    typeof row.salt !== "string" ||
    typeof row.wrap_blob !== "string" ||
    typeof row.label !== "string"
  ) {
    throw new JobExecutionError(INVALID_VAULT_FILE);
  }
  return {
    slot_type: slotType,
    salt: row.salt,
    wrap_blob: row.wrap_blob,
    label: row.label,
    credential_id: typeof row.credential_id === "string" ? row.credential_id : null,
    verifier_hash: typeof row.verifier_hash === "string" ? row.verifier_hash : null,
  };
}

export function parseVaultFile(raw: string): BackupVaultFile {
  const parsed = JSON.parse(raw) as { slots?: unknown };
  if (!Array.isArray(parsed.slots)) {
    throw new JobExecutionError("Vault file is invalid.");
  }
  return { slots: parsed.slots.map(parseVaultSlotRow) };
}
