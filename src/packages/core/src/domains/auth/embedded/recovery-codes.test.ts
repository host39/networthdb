import { describe, expect, test } from "bun:test";
import {
  generateRecoveryCodes,
  hashRecoveryCode,
  normalizeRecoverySecret,
} from "@core/domains/auth/embedded/recovery-codes";
import type { TokenDigest } from "@core/ports/auth";

const testTokens: TokenDigest = {
  randomHex(byteLength: number) {
    return "a".repeat(byteLength * 2);
  },
  randomBase64Url(byteLength: number) {
    return "a".repeat(byteLength);
  },
  sha256Hex(value: string) {
    return `hash:${value}`;
  },
};

describe("recovery codes", () => {
  test("normalizes recovery secrets", () => {
    expect(normalizeRecoverySecret(" ab-cd ")).toBe("ABCD");
  });

  test("generates recovery codes", () => {
    const generated = generateRecoveryCodes(testTokens);
    expect(generated.plain).toHaveLength(10);
    expect(generated.hashes).toHaveLength(10);
    expect(hashRecoveryCode(testTokens, generated.plain[0])).toBe(generated.hashes[0]);
  });

  test("codes are five groups of four hex digits, with nothing else in them", () => {
    const tokens: TokenDigest = {
      ...testTokens,
      randomHex: (byteLength) =>
        Array.from(crypto.getRandomValues(new Uint8Array(byteLength)), (byte) =>
          byte.toString(16).padStart(2, "0")
        ).join(""),
    };
    for (const code of generateRecoveryCodes(tokens).plain) {
      expect(code).toMatch(/^[0-9A-F]{4}(-[0-9A-F]{4}){4}$/);
    }
  });
});
