import { generateMnemonic } from "@scure/bip39";
import { wordlist } from "@scure/bip39/wordlists/english.js";
import {
  asBufferSource,
  decodeBase64url,
  encodeBase64url,
  randomBytes,
  unwrapDEK,
  wrapDEK,
} from "@web/utils/crypto/aes";
import { deriveSlotKeys } from "@web/utils/crypto/kdf";
import { packE2EEBlob, unpackE2EEBlob } from "@web/utils/crypto/vault/fields";
import type { VaultSlotMaterial, VaultSlotType } from "@web/utils/crypto/vault/types";

const PRF_HKDF_INFO = new TextEncoder().encode("networth-vault-kek");

async function derivePRFKEK(prfOutput: Uint8Array, prfSalt: Uint8Array): Promise<CryptoKey> {
  const baseKey = await crypto.subtle.importKey("raw", asBufferSource(prfOutput), "HKDF", false, [
    "deriveBits",
  ]);
  const bits = await crypto.subtle.deriveBits(
    {
      name: "HKDF",
      hash: "SHA-256",
      salt: asBufferSource(prfSalt),
      info: PRF_HKDF_INFO,
    },
    baseKey,
    256
  );
  return crypto.subtle.importKey("raw", bits, { name: "AES-GCM", length: 256 }, false, [
    "wrapKey",
    "unwrapKey",
  ]);
}

type SlotSecret = string | Uint8Array;

async function slotKeys(
  slotType: VaultSlotType,
  secret: SlotSecret,
  salt: Uint8Array
): Promise<{ kek: CryptoKey; verifier?: string }> {
  if (slotType === "webauthn_prf") {
    if (!(secret instanceof Uint8Array)) {
      throw new Error("PRF slot requires Uint8Array secret");
    }
    return { kek: await derivePRFKEK(secret, salt) };
  }
  if (typeof secret !== "string") {
    throw new Error("passphrase and recovery phrase slots require string secret");
  }
  return deriveSlotKeys(secret, salt);
}

export async function wrapDEKForSlot(
  dek: CryptoKey,
  slotType: VaultSlotType,
  secret: SlotSecret,
  existingSalt?: Uint8Array
): Promise<{ salt: string; wrapBlob: string; verifier?: string }> {
  const salt = existingSalt ?? randomBytes(16);
  const { kek, verifier } = await slotKeys(slotType, secret, salt);
  const wrapped = await wrapDEK(kek, dek);
  return {
    salt: encodeBase64url(salt),
    wrapBlob: packE2EEBlob(encodeBase64url(wrapped.nonce), encodeBase64url(wrapped.ciphertext)),
    verifier,
  };
}

export async function unwrapSlot(slot: VaultSlotMaterial, secret: SlotSecret): Promise<CryptoKey> {
  const { kek } = await slotKeys(slot.slotType, secret, decodeBase64url(slot.salt));
  const { nonce, ciphertext } = unpackE2EEBlob(slot.wrapBlob);
  return unwrapDEK(kek, decodeBase64url(ciphertext), decodeBase64url(nonce));
}

/**
 * The server-checkable proof for the recovery phrase behind one of `slots`, or null when the
 * phrase opens none of them. Opening the slot locally first avoids sending a wrong proof.
 */
export async function phraseVerifier(
  slots: VaultSlotMaterial[],
  phrase: string
): Promise<string | null> {
  for (const slot of slots.filter((entry) => entry.slotType === "recovery_phrase")) {
    const { kek, verifier } = await deriveSlotKeys(phrase, decodeBase64url(slot.salt));
    const { nonce, ciphertext } = unpackE2EEBlob(slot.wrapBlob);
    try {
      await unwrapDEK(kek, decodeBase64url(ciphertext), decodeBase64url(nonce));
      return verifier;
    } catch {
      // try the next phrase slot
    }
  }
  return null;
}

export function credentialIdsMatch(stored: string | null | undefined, asserted: string): boolean {
  if (!stored || !asserted) {
    return false;
  }
  if (stored === asserted) {
    return true;
  }
  try {
    return encodeBase64url(decodeBase64url(stored)) === encodeBase64url(decodeBase64url(asserted));
  } catch {
    return false;
  }
}

const MIN_PASSPHRASE_LENGTH = 12;

/** The reason a new vault passphrase is unacceptable, or null when it is fine. */
export function validatePassphrase(passphrase: string, confirmation: string): string | null {
  if (passphrase.length < MIN_PASSPHRASE_LENGTH) {
    return `Vault passphrase must be at least ${MIN_PASSPHRASE_LENGTH} characters.`;
  }
  if (passphrase !== confirmation) {
    return "Passphrases do not match.";
  }
  return null;
}

export function findPassphraseSlot<T extends VaultSlotMaterial>(slots: T[]): T | undefined {
  return slots.find((slot) => slot.slotType === "passphrase");
}

export function generateRecoveryPhrase(): string {
  return generateMnemonic(wordlist, 128);
}

/** A new vault: a fresh DEK wrapped by a passphrase the server never receives. */
export async function createVault(passphrase: string): Promise<{
  dek: CryptoKey;
  slot: { salt: string; wrapBlob: string };
}> {
  const dek = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, true, [
    "encrypt",
    "decrypt",
  ]);
  const { salt, wrapBlob } = await wrapDEKForSlot(dek, "passphrase", passphrase);
  return { dek, slot: { salt, wrapBlob } };
}
