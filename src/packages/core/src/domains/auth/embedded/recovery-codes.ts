import { RECOVERY_CODE_COUNT } from "@core/domains/auth/constants";
import type { TokenDigest } from "@core/ports/auth";

export function normalizeRecoverySecret(secret: string): string {
  return secret.trim().toUpperCase().replaceAll("-", "").replace(/\s+/g, "");
}

export function hashRecoveryCode(tokens: TokenDigest, code: string): string {
  const normalized = normalizeRecoverySecret(code);
  return tokens.sha256Hex(normalized);
}

export function generateRecoveryCodes(tokens: TokenDigest): { plain: string[]; hashes: string[] } {
  const plain: string[] = [];
  const hashes: string[] = [];

  for (let index = 0; index < RECOVERY_CODE_COUNT; index += 1) {
    // 80 random bits as 20 hex digits in groups of four: no look-alike or punctuation characters.
    const code = (tokens.randomHex(10).toUpperCase().match(/.{4}/g) ?? []).join("-");
    plain.push(code);
    hashes.push(hashRecoveryCode(tokens, code));
  }

  return { plain, hashes };
}
