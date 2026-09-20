import type { AuthenticationExtensionsClientInputs as SimpleWebAuthnExtensions } from "@simplewebauthn/browser";
import type { VaultSlot } from "@web/utils/api/routes/auth/types";
import {
  asBufferSource,
  decodeBase64url,
  encodeBase64url,
  randomBytes,
} from "@web/utils/crypto/aes";
import { credentialIdsMatch } from "@web/utils/crypto/vault/slots";
import type { WebAuthnUnlockContext } from "@web/utils/crypto/vault/types";

// A passkey prompt left open must end on its own, or the dialog behind it stays stuck.
const PROMPT_TIMEOUT_MS = 120_000;

type PrfExtensionResults = {
  first?: BufferSource;
};

/**
 * Asks every linked passkey for its vault secret. Each passkey gets its own salt through
 * `evalByCredential`, so any number of passkeys can be linked and whichever one the user picks
 * answers with the output for its own slot.
 */
export function buildPrfAuthenticationExtensions(
  slots: VaultSlot[]
): SimpleWebAuthnExtensions | undefined {
  const byCredential: Record<string, { first: BufferSource }> = {};
  for (const slot of slots) {
    if (slot.slotType === "webauthn_prf" && slot.credentialId) {
      byCredential[slot.credentialId] = { first: asBufferSource(decodeBase64url(slot.salt)) };
    }
  }
  if (Object.keys(byCredential).length === 0) {
    return undefined;
  }
  return { prf: { evalByCredential: byCredential } } as unknown as SimpleWebAuthnExtensions;
}

export function extractWebAuthnUnlockContext(
  credentialId: string,
  clientExtensionResults: unknown,
  prfSlots: VaultSlot[]
): WebAuthnUnlockContext | null {
  const output = readPrfResults(clientExtensionResults)?.first;
  const linked = prfSlots.some((slot) => credentialIdsMatch(slot.credentialId, credentialId));
  if (!output || !linked) {
    return null;
  }
  return { credentialId, prfOutput: new Uint8Array(output) };
}

/** The vault secret `credentialIdBase64` derives from `prfSalt`, for linking it as a new key. */
export async function registerVaultPrf(
  credentialIdBase64: string,
  prfSalt: Uint8Array
): Promise<Uint8Array> {
  const credential = (await navigator.credentials.get({
    publicKey: {
      challenge: asBufferSource(randomBytes(32)),
      rpId: window.location.hostname,
      allowCredentials: [
        { id: asBufferSource(decodeBase64url(credentialIdBase64)), type: "public-key" as const },
      ],
      userVerification: "required",
      timeout: PROMPT_TIMEOUT_MS,
      extensions: {
        prf: { eval: { first: asBufferSource(prfSalt) } },
      } as unknown as AuthenticationExtensionsClientInputs,
    },
  })) as PublicKeyCredential | null;

  if (!credential) {
    throw new Error("Passkey authentication was cancelled.");
  }

  const output = readPrfResults(credential.getClientExtensionResults())?.first;
  if (!output) {
    throw new Error(
      "This passkey cannot provide a vault key. Remove it, register it again, and retry; if it still fails, the key does not support this."
    );
  }
  return new Uint8Array(output);
}

export async function authenticateVaultPrf(prfSlots: VaultSlot[]): Promise<WebAuthnUnlockContext> {
  const extensions = buildPrfAuthenticationExtensions(prfSlots);
  const allowCredentials = prfSlots
    .filter((slot) => slot.credentialId)
    .map((slot) => ({
      id: asBufferSource(decodeBase64url(slot.credentialId as string)),
      type: "public-key" as const,
    }));
  if (!extensions || allowCredentials.length === 0) {
    throw new Error("No passkey vault slots configured.");
  }

  const credential = (await navigator.credentials.get({
    publicKey: {
      challenge: asBufferSource(randomBytes(32)),
      rpId: window.location.hostname,
      allowCredentials,
      userVerification: "required",
      timeout: PROMPT_TIMEOUT_MS,
      extensions: extensions as unknown as AuthenticationExtensionsClientInputs,
    },
  })) as PublicKeyCredential | null;

  if (!credential) {
    throw new Error("Passkey authentication was cancelled.");
  }

  const credentialId = encodeBase64url(new Uint8Array(credential.rawId));
  const context = extractWebAuthnUnlockContext(
    credentialId,
    credential.getClientExtensionResults(),
    prfSlots
  );
  if (!context) {
    throw new Error("This passkey did not return vault key material. Try another unlock method.");
  }
  return context;
}

function readPrfResults(clientExtensionResults: unknown): { first?: ArrayBuffer } | null {
  if (!clientExtensionResults || typeof clientExtensionResults !== "object") {
    return null;
  }
  const prf = (clientExtensionResults as { prf?: { results?: PrfExtensionResults } }).prf?.results;
  if (!prf) {
    return null;
  }
  return { first: toArrayBuffer(prf.first) };
}

function toArrayBuffer(value: BufferSource | undefined): ArrayBuffer | undefined {
  if (value === undefined) {
    return undefined;
  }
  if (value instanceof ArrayBuffer) {
    return value;
  }
  return value.buffer.slice(value.byteOffset, value.byteOffset + value.byteLength) as ArrayBuffer;
}
