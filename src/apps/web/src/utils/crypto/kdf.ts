import { asBufferSource, encodeBase64url } from "@web/utils/crypto/aes";
import { argon2id } from "hash-wasm";

const ARGON2_MEMORY_KIB = 65_536;
const ARGON2_ITERATIONS = 2;
/** Single lane — better for browser main-thread unlock. */
const ARGON2_PARALLELISM = 1;
const KEY_BYTES = 32;

type SlotKeys = {
  /** Wraps the DEK. Never leaves the browser. */
  kek: CryptoKey;
  /**
   * Proves knowledge of the secret to the server (account recovery). It is the second half of
   * the same Argon2id output, so it reveals nothing about `kek`.
   */
  verifier: string;
};

/**
 * Derive the keys for a vault slot from its secret (vault passphrase or recovery phrase).
 * Argon2id (hash-wasm) makes a leaked wrap blob expensive to guess offline.
 */
export async function deriveSlotKeys(secret: string, salt: Uint8Array): Promise<SlotKeys> {
  const raw = await argon2id({
    password: secret,
    salt,
    parallelism: ARGON2_PARALLELISM,
    iterations: ARGON2_ITERATIONS,
    memorySize: ARGON2_MEMORY_KIB,
    hashLength: KEY_BYTES * 2,
    outputType: "binary",
  });

  const kek = await crypto.subtle.importKey(
    "raw",
    asBufferSource(raw.subarray(0, KEY_BYTES)),
    { name: "AES-GCM", length: 256 },
    false,
    ["wrapKey", "unwrapKey"]
  );
  return { kek, verifier: encodeBase64url(raw.subarray(KEY_BYTES)) };
}
