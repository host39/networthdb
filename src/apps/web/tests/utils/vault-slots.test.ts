import { expect, test } from "bun:test";
import { clearDEK, readDEK, restoreDEK, wrappableDEK, writeDEK } from "@web/utils/crypto/session";
import {
  openField,
  phraseVerifier,
  sealField,
  unlockVaultManual,
  validatePassphrase,
  wrapDEKForSlot,
} from "@web/utils/crypto/vault";
import { createVault } from "@web/utils/crypto/vault/slots";

const passphrase = "correct horse battery staple";
const phraseOne =
  "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
const phraseTwo = "legal winner thank year wave sausage worth useful legal winner thank yellow";

async function phraseSlot(dek: CryptoKey, phrase: string) {
  const wrapped = await wrapDEKForSlot(dek, "recovery_phrase", phrase);
  return { slotType: "recovery_phrase", ...wrapped };
}

test("the vault passphrase opens the vault and a wrong one does not", async () => {
  const { dek, slot } = await createVault(passphrase);
  const blob = await sealField(dek, "Alice");
  const slots = [{ slotType: "passphrase", ...slot }];

  const unlocked = await unlockVaultManual(slots, { passphrase });
  expect(await openField(unlocked, blob)).toBe("Alice");

  await expect(unlockVaultManual(slots, { passphrase: "wrong passphrase" })).rejects.toThrow();
});

test("multiple recovery phrase slots unlock with either phrase", async () => {
  const { dek, slot } = await createVault(passphrase);
  const blob = await sealField(dek, "Bob");
  const slots = [
    { slotType: "passphrase", ...slot },
    await phraseSlot(dek, phraseOne),
    await phraseSlot(dek, phraseTwo),
  ];

  const fromOne = await unlockVaultManual(slots, { recoveryPhrase: phraseOne });
  expect(await openField(fromOne, blob)).toBe("Bob");

  const fromTwo = await unlockVaultManual(slots, { recoveryPhrase: phraseTwo });
  expect(await openField(fromTwo, blob)).toBe("Bob");
});

test("a recovery phrase slot carries a verifier that the phrase reproduces", async () => {
  const { dek } = await createVault(passphrase);
  const one = await phraseSlot(dek, phraseOne);
  const two = await phraseSlot(dek, phraseTwo);

  expect(one.verifier).toMatch(/^[A-Za-z0-9_-]{43}$/);
  expect(one.verifier).not.toBe(two.verifier);
  expect(await phraseVerifier([one, two], phraseTwo)).toBe(two.verifier as string);
  expect(await phraseVerifier([one], phraseTwo)).toBeNull();
});

test("passkey slots have no verifier", async () => {
  const { dek } = await createVault(passphrase);
  const wrapped = await wrapDEKForSlot(dek, "passphrase", passphrase);
  const prf = await wrapDEKForSlot(dek, "webauthn_prf", crypto.getRandomValues(new Uint8Array(32)));

  expect(wrapped.verifier).toBeDefined();
  expect(prf.verifier).toBeUndefined();
});

const alice = { id: "alice", vaultSlots: [{ id: "slot-a" }] };

test("the stored DEK works for fields but cannot be exported", async () => {
  const { dek } = await createVault(passphrase);
  const blob = await sealField(dek, "Carol");
  await writeDEK(dek, alice);

  const stored = await readDEK();
  if (!stored) {
    throw new Error("missing stored DEK");
  }
  expect(stored.extractable).toBe(false);
  expect(await openField(stored, blob)).toBe("Carol");
  await expect(crypto.subtle.exportKey("raw", stored)).rejects.toThrow();
  expect(wrappableDEK()?.extractable).toBe(true);
});

// Signing in again with a kept key must reuse it, not go through the unlock path that stores one.
test("a restored DEK cannot be stored again", async () => {
  const { dek } = await createVault("a vault passphrase");
  await writeDEK(dek, alice);
  const kept = await restoreDEK(alice);
  if (!kept) {
    throw new Error("missing kept key");
  }

  await expect(writeDEK(kept, alice)).rejects.toThrow();
  expect(await restoreDEK(alice)).toBe(kept);
  await clearDEK();
});

test("a stored DEK is never handed to another user", async () => {
  const { dek } = await createVault(passphrase);
  await writeDEK(dek, alice);

  expect(await restoreDEK({ id: "bob", vaultSlots: [{ id: "slot-a" }] })).toBeNull();
  expect(await readDEK()).toBeNull();
  expect(wrappableDEK()).toBeNull();
});

test("a stored DEK is dropped when the vault's slots were all replaced", async () => {
  const { dek } = await createVault(passphrase);
  await writeDEK(dek, alice);

  expect(await restoreDEK({ id: "alice", vaultSlots: [{ id: "slot-new" }] })).toBeNull();
  expect(await readDEK()).toBeNull();
});

test("a stored DEK survives adding and removing individual slots", async () => {
  const { dek } = await createVault(passphrase);
  await writeDEK(dek, alice);

  const grown = { id: "alice", vaultSlots: [{ id: "slot-a" }, { id: "slot-b" }] };
  expect(await restoreDEK(grown)).not.toBeNull();
  expect(await restoreDEK({ id: "alice", vaultSlots: [{ id: "slot-b" }] })).not.toBeNull();
});

test("a write that started before logout does not bring the key back", async () => {
  const { dek } = await createVault(passphrase);
  const writing = writeDEK(dek, alice);
  await clearDEK();
  await writing;

  expect(await readDEK()).toBeNull();
  expect(await restoreDEK(alice)).toBeNull();
});

test("validatePassphrase enforces length and confirmation", () => {
  expect(validatePassphrase("short", "short")).toContain("at least 12");
  expect(validatePassphrase(passphrase, "something else")).toBe("Passphrases do not match.");
  expect(validatePassphrase(passphrase, passphrase)).toBeNull();
});
