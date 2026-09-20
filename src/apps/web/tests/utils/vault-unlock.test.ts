import { expect, test } from "bun:test";
import type { MeResponse } from "@web/utils/api/routes/auth/types";
import { encodeBase64url } from "@web/utils/crypto/aes";
import { clearDEK, writeDEK } from "@web/utils/crypto/session";
import {
  buildPrfAuthenticationExtensions,
  credentialIdsMatch,
  extractWebAuthnUnlockContext,
  listUnlockMethods,
  tryAutoUnlock,
  wrapDEKForSlot,
} from "@web/utils/crypto/vault";
import { createVault } from "@web/utils/crypto/vault/slots";

const phrase =
  "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";

function meWithSlots(slots: MeResponse["vaultSlots"], initialized = true): MeResponse {
  return {
    id: "user-1",
    username: "alice",
    role: "user",
    multifactorEnabled: false,
    multifactorMethods: [],
    recoveryCodesEnabled: false,
    recoveryEmailEnabled: false,
    recoveryEmailSetAt: null,
    vaultInitialized: initialized,
    vaultSlots: slots,
    displayName: null,
    clientSettings: null,
  };
}

async function phraseSlot(dek: CryptoKey) {
  const wrapped = await wrapDEKForSlot(dek, "recovery_phrase", phrase);
  return { slotType: "recovery_phrase", salt: wrapped.salt, wrapBlob: wrapped.wrapBlob };
}

test("listUnlockMethods reflects configured slot types", async () => {
  const { dek, slot } = await createVault("a vault passphrase");
  const methods = listUnlockMethods([{ slotType: "passphrase", ...slot }, await phraseSlot(dek)]);
  expect(methods).toEqual(["passphrase", "recovery_phrase"]);
});

test("tryAutoUnlock never unlocks from sign-in alone", async () => {
  clearDEK();
  const { dek, slot } = await createVault("a vault passphrase");
  const me = meWithSlots([
    { id: "slot-0", slotType: "passphrase", ...slot, credentialId: null, label: "" },
    { id: "slot-1", ...(await phraseSlot(dek)), credentialId: null, label: "" },
  ]);

  expect(await tryAutoUnlock(me, {})).toEqual({
    kind: "manual_required",
    methods: ["passphrase", "recovery_phrase"],
  });
});

test("tryAutoUnlock does not hand back a kept key as a fresh unlock", async () => {
  const { dek, slot } = await createVault("a vault passphrase");
  const me = meWithSlots([
    { id: "slot-0", slotType: "passphrase", ...slot, credentialId: null, label: "" },
  ]);
  await writeDEK(dek, me);

  expect((await tryAutoUnlock(me, {})).kind).toBe("manual_required");
  await clearDEK();
});

test("tryAutoUnlock returns no_vault when vault is not initialized", async () => {
  const result = await tryAutoUnlock(meWithSlots([], false), {});
  expect(result).toEqual({ kind: "no_vault" });
});

test("tryAutoUnlock unlocks with matching webauthn PRF slot", async () => {
  clearDEK();
  const dek = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, true, [
    "encrypt",
    "decrypt",
  ]);
  const prfOutput = new Uint8Array(32);
  crypto.getRandomValues(prfOutput);
  const credentialId = "cred-abc";
  const wrapped = await wrapDEKForSlot(dek, "webauthn_prf", prfOutput);
  const me = meWithSlots([
    {
      id: "prf-1",
      slotType: "webauthn_prf",
      salt: wrapped.salt,
      wrapBlob: wrapped.wrapBlob,
      credentialId: credentialId,
      label: "Primary passkey",
    },
  ]);

  const result = await tryAutoUnlock(me, {
    webauthn: { credentialId, prfOutput },
  });
  expect(result.kind).toBe("unlocked");
});

test("credentialIdsMatch accepts base64url-normalized credential ids", () => {
  expect(credentialIdsMatch("YQ", "YQ")).toBe(true);
});

test("every linked passkey gets its own salt, and only its own answer unlocks", () => {
  const slots = ["A", "B", "C"].map((name, index) => ({
    id: `slot-${name}`,
    slotType: "webauthn_prf",
    salt: encodeBase64url(new Uint8Array(16).fill(index + 1)),
    wrapBlob: "x.y",
    credentialId: `cred${name}`,
    label: name,
  }));

  const extensions = buildPrfAuthenticationExtensions(slots) as unknown as {
    prf: { evalByCredential: Record<string, { first: Uint8Array }> };
  };
  expect(Object.keys(extensions.prf.evalByCredential)).toEqual(["credA", "credB", "credC"]);
  expect(extensions.prf.evalByCredential.credC?.first[0]).toBe(3);

  const answer = { prf: { results: { first: new Uint8Array(32).fill(7) } } };
  expect(extractWebAuthnUnlockContext("credC", answer, slots)?.prfOutput[0]).toBe(7);
  expect(extractWebAuthnUnlockContext("unlinked", answer, slots)).toBeNull();
});
