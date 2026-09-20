import { fetchMe, initializeVault } from "@web/utils/api/routes/auth";
import type { MeResponse } from "@web/utils/api/routes/auth/types";
import {
  createVault,
  credentialIdsMatch,
  findPassphraseSlot,
  unwrapSlot,
  wrapDEKForSlot,
} from "@web/utils/crypto/vault/slots";
import type {
  AutoUnlockResult,
  UnlockContext,
  UnlockMethod,
  VaultSlot,
  VaultSlotMaterial,
} from "@web/utils/crypto/vault/types";

// Shown to the user as-is, so it says what to do instead of naming an internal state.
const UNLOCK_FAILED = "That did not unlock your vault. Check it and try again.";

export function listUnlockMethods(slots: VaultSlotMaterial[]): UnlockMethod[] {
  const methods: UnlockMethod[] = [];
  if (findPassphraseSlot(slots)) {
    methods.push("passphrase");
  }
  if (slots.some((slot) => slot.slotType === "recovery_phrase")) {
    methods.push("recovery_phrase");
  }
  if (slots.some((slot) => slot.slotType === "webauthn_prf")) {
    methods.push("webauthn");
  }
  return methods;
}

async function unlockSlots(slots: VaultSlotMaterial[], ctx: UnlockContext): Promise<CryptoKey> {
  if (ctx.passphrase) {
    const passphraseSlot = findPassphraseSlot(slots);
    if (passphraseSlot) {
      try {
        return await unwrapSlot(passphraseSlot, ctx.passphrase);
      } catch {
        // try other slots
      }
    }
  }
  if (ctx.recoveryPhrase) {
    for (const slot of slots.filter((entry) => entry.slotType === "recovery_phrase")) {
      try {
        return await unwrapSlot(slot, ctx.recoveryPhrase);
      } catch {
        // try next phrase slot
      }
    }
  }
  throw new Error(UNLOCK_FAILED);
}

async function unlockWithWebAuthnPRF(
  slots: VaultSlot[],
  credentialId: string,
  prfOutput: Uint8Array
): Promise<CryptoKey> {
  const slot = slots.find(
    (entry) =>
      entry.slotType === "webauthn_prf" && credentialIdsMatch(entry.credentialId, credentialId)
  );
  if (!slot) {
    throw new Error(UNLOCK_FAILED);
  }
  return unwrapSlot(slot, prfOutput);
}

export async function tryAutoUnlock(me: MeResponse, ctx: UnlockContext): Promise<AutoUnlockResult> {
  if (!me.vaultInitialized) {
    return { kind: "no_vault" };
  }

  const slots = me.vaultSlots;
  if (ctx.webauthn) {
    try {
      const dek = await unlockWithWebAuthnPRF(
        slots,
        ctx.webauthn.credentialId,
        ctx.webauthn.prfOutput
      );
      return { kind: "unlocked", dek };
    } catch {
      // fall through
    }
  }

  return { kind: "manual_required", methods: listUnlockMethods(slots) };
}

export async function unlockVaultManual(
  slots: VaultSlotMaterial[],
  ctx: UnlockContext
): Promise<CryptoKey> {
  if (ctx.webauthn) {
    return unlockWithWebAuthnPRF(
      slots as VaultSlot[],
      ctx.webauthn.credentialId,
      ctx.webauthn.prfOutput
    );
  }
  return unlockSlots(slots, ctx);
}

/**
 * Create the vault for a signed-in user who has none: one slot for the passphrase and one for a
 * recovery phrase, so a forgotten passphrase or lost second factor is never a dead end.
 */
export async function setupVault(
  sessionToken: string,
  passphrase: string,
  recoveryPhrase: string
): Promise<{ dek: CryptoKey; me: MeResponse }> {
  const { dek, slot } = await createVault(passphrase);
  const phraseSlot = await wrapDEKForSlot(dek, "recovery_phrase", recoveryPhrase);
  await initializeVault(sessionToken, {
    slots: [
      { slotType: "passphrase", ...slot },
      { slotType: "recovery_phrase", ...phraseSlot, label: "Recovery phrase" },
    ],
  });
  return { dek, me: await fetchMe(sessionToken) };
}
