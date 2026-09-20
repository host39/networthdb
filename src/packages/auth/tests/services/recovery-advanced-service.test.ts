import { describe, expect, test } from "bun:test";
import { WebAuthnCredential } from "@core/domains/auth/entities/webauthn-credential";
import { isSessionTokenPair } from "@core/domains/auth/helpers";
import {
  VAULT_SLOT_TYPE_PASSPHRASE,
  VAULT_SLOT_TYPE_RECOVERY_PHRASE,
  VAULT_SLOT_TYPE_WEBAUTHN_PRF,
} from "@core/domains/user/vault/constants";
import { VaultSlot } from "@core/domains/user/vault/entities/vault-slot";
import { UnauthorizedError, ValidationError } from "@core/shared/errors/domain-error";
import { firstElement } from "@ndb/core/tests";
import {
  createTestAuthServices,
  parseEmailToken,
  type TestAuthServices,
} from "@tests/auth/helpers";
import { getByUsername } from "@tests/auth/helpers/helpers";

const DUMMY_SALT = "AQIDBAUGBwgJCgsMDQ4PEA";
const DUMMY_WRAP = "abc.def";
const PHRASE_SALT = "BQIDBAUGBwgJCgsMDQ4PEB";
const PHRASE_WRAP = "ghi.jkl";
const VERIFIER = "v".repeat(43);

describe("RecoveryService advanced recovery", () => {
  test("beginAdvanced sends email when phrase slot exists", async () => {
    const services = await createTestAuthServices("frank", "password123");
    const user = await getByUsername(services.users, "frank");

    await services.auth.recovery.updateEmail(user.id, "aal1", "password123", "frank@example.com");
    await services.vault.initialize(user.id, "aal1", [
      {
        slotType: VAULT_SLOT_TYPE_PASSPHRASE,
        salt: DUMMY_SALT,
        wrapBlob: DUMMY_WRAP,
        password: "password123",
      },
      {
        slotType: VAULT_SLOT_TYPE_RECOVERY_PHRASE,
        salt: PHRASE_SALT,
        wrapBlob: PHRASE_WRAP,
        label: "backup phrase",
        verifier: VERIFIER,
      },
    ]);

    services.emailSender.clearMessages();
    const result = await services.auth.recovery.beginAdvanced("frank", "frank@example.com");
    expect(result.message).toContain("if an account exists");
    expect(services.emailSender.messages).toHaveLength(1);
    expect(services.emailSender.messages[0]?.subject).toBe("Advanced recovery request");
  });

  test("beginAdvanced does not email password-only vault", async () => {
    const services = await createTestAuthServices("gina", "password123");
    const user = await getByUsername(services.users, "gina");

    await services.auth.recovery.updateEmail(user.id, "aal1", "password123", "gina@example.com");
    await services.vault.initialize(user.id, "aal1", [
      {
        slotType: VAULT_SLOT_TYPE_PASSPHRASE,
        salt: DUMMY_SALT,
        wrapBlob: DUMMY_WRAP,
        password: "password123",
      },
    ]);

    services.emailSender.clearMessages();
    const result = await services.auth.recovery.beginAdvanced("gina", "gina@example.com");
    expect(result.message).toContain("if an account exists");
    expect(services.emailSender.messages).toHaveLength(0);
  });

  test("advancedContext returns vault recovery methods", async () => {
    const services = await createTestAuthServices("hank", "password123");
    const user = await getByUsername(services.users, "hank");

    await services.auth.recovery.updateEmail(user.id, "aal1", "password123", "hank@example.com");
    await services.vault.initialize(user.id, "aal1", [
      {
        slotType: VAULT_SLOT_TYPE_PASSPHRASE,
        salt: DUMMY_SALT,
        wrapBlob: DUMMY_WRAP,
        password: "password123",
      },
      {
        slotType: VAULT_SLOT_TYPE_RECOVERY_PHRASE,
        salt: PHRASE_SALT,
        wrapBlob: PHRASE_WRAP,
        label: "backup phrase",
        verifier: VERIFIER,
      },
    ]);

    await services.auth.recovery.beginAdvanced("hank", "hank@example.com");
    const recoveryToken = parseEmailToken(
      firstElement(services.emailSender.messages, "email").body
    );
    const context = await services.auth.recovery.getContext(recoveryToken);

    expect(context.vault.initialize).toBe(true);
    expect(context.vault.recoveryMethods).toEqual([VAULT_SLOT_TYPE_RECOVERY_PHRASE]);
    expect(
      context.vault.slots.some((slot) => slot.slotType === VAULT_SLOT_TYPE_RECOVERY_PHRASE)
    ).toBe(true);
  });

  async function startRecovery(username: string) {
    const services = await createTestAuthServices(username, "password123", "user", false);
    const user = await getByUsername(services.users, username);
    const email = `${username}@example.com`;

    await services.auth.recovery.updateEmail(user.id, "aal1", "password123", email);
    await services.vault.initialize(user.id, "aal1", [
      { slotType: VAULT_SLOT_TYPE_PASSPHRASE, salt: DUMMY_SALT, wrapBlob: DUMMY_WRAP },
      {
        slotType: VAULT_SLOT_TYPE_RECOVERY_PHRASE,
        salt: PHRASE_SALT,
        wrapBlob: PHRASE_WRAP,
        label: "backup phrase",
        verifier: VERIFIER,
      },
    ]);

    services.emailSender.clearMessages();
    await services.auth.recovery.beginAdvanced(username, email);
    const token = parseEmailToken(firstElement(services.emailSender.messages, "email").body);
    return { services, token };
  }

  test("advancedContext hides the passphrase slot from the link holder", async () => {
    const { services, token } = await startRecovery("jade");
    const context = await services.auth.recovery.getContext(token);

    expect(context.vault.slots.map((slot) => slot.slotType)).toEqual([
      VAULT_SLOT_TYPE_RECOVERY_PHRASE,
    ]);
  });

  test("completeAdvanced with the phrase verifier resets the password and leaves the vault", async () => {
    const { services, token } = await startRecovery("iris");
    const before = await services.vault.get((await getByUsername(services.users, "iris")).id);

    await services.auth.recovery.completeAdvanced({
      token,
      newPassword: "resetpass789",
      phraseVerifier: VERIFIER,
    });

    const updated = await getByUsername(services.users, "iris");
    expect(updated.multifactorEnabled).toBe(false);
    expect(updated.totp.hasTotp()).toBe(false);
    expect(await services.vault.get(updated.id)).toEqual(before);

    const login = await services.auth.login("iris", "resetpass789");
    expect(isSessionTokenPair(login)).toBe(true);
  });

  test("completeAdvanced rejects the emailed link without a proof", async () => {
    const { services, token } = await startRecovery("kyle");

    await expect(
      services.auth.recovery.completeAdvanced({ token, newPassword: "resetpass789" })
    ).rejects.toThrow(ValidationError);
    await expect(
      services.auth.recovery.completeAdvanced({
        token,
        newPassword: "resetpass789",
        phraseVerifier: "x".repeat(43),
      })
    ).rejects.toThrow(UnauthorizedError);

    const login = await services.auth.login("kyle", "password123");
    expect(isSessionTokenPair(login)).toBe(true);
  });

  test("completeAdvanced spends the link once", async () => {
    const { services, token } = await startRecovery("lena");
    const input = { token, newPassword: "resetpass789", phraseVerifier: VERIFIER };

    await services.auth.recovery.completeAdvanced(input);

    await expect(services.auth.recovery.completeAdvanced(input)).rejects.toThrow();
  });

  async function addPasskey(services: TestAuthServices, userId: string, name: string) {
    const credentialId = Buffer.from(name);
    await services.webauthnCredentials.create(
      new WebAuthnCredential(
        crypto.randomUUID(),
        userId,
        credentialId,
        Buffer.alloc(32),
        "none",
        "internal",
        0,
        false,
        false,
        name,
        Buffer.alloc(16),
        new Date()
      )
    );
    await services.vaultSlots.create(
      VaultSlot.create({
        userId,
        slotType: VAULT_SLOT_TYPE_WEBAUTHN_PRF,
        salt: DUMMY_SALT,
        wrapBlob: DUMMY_WRAP,
        credentialId,
      })
    );
    return credentialId;
  }

  test("a passkey slot counts for recovery only while its passkey is registered", async () => {
    const { services } = await startRecovery("mona");
    const user = await getByUsername(services.users, "mona");
    await addPasskey(services, user.id, "laptop");

    expect(await services.vault.recoveryMethods(user.id)).toEqual([
      VAULT_SLOT_TYPE_RECOVERY_PHRASE,
      VAULT_SLOT_TYPE_WEBAUTHN_PRF,
    ]);

    await services.webauthnCredentials.delete({ userId: user.id });
    expect(await services.vault.recoveryMethods(user.id)).toEqual([
      VAULT_SLOT_TYPE_RECOVERY_PHRASE,
    ]);
  });

  test("recovery keeps the passkey that proved it and drops slots of the others", async () => {
    const { services } = await startRecovery("nico");
    const user = await getByUsername(services.users, "nico");
    const kept = await addPasskey(services, user.id, "laptop");
    await addPasskey(services, user.id, "phone");

    const cleared = await services.auth.multifactor.clear(user, kept);
    await services.vault.pruneSlots(user.id);

    expect(cleared.multifactorEnabled).toBe(true);
    const credentials = await services.webauthnCredentials.findByFilters({ userId: user.id });
    expect(credentials.map((credential) => credential.name)).toEqual(["laptop"]);
    const slots = await services.vaultSlots.findByFilters({
      userId: user.id,
      slotType: VAULT_SLOT_TYPE_WEBAUTHN_PRF,
    });
    expect(slots.map((slot) => slot.credentialId)).toEqual([kept]);
  });

  test("phrase recovery removes every passkey and its vault slot", async () => {
    const { services, token } = await startRecovery("opal");
    const user = await getByUsername(services.users, "opal");
    await addPasskey(services, user.id, "laptop");

    await services.auth.recovery.completeAdvanced({
      token,
      newPassword: "resetpass789",
      phraseVerifier: VERIFIER,
    });

    expect(await services.webauthnCredentials.aggregate({ userId: user.id })).toBe(0);
    const slots = await services.vaultSlots.findByFilters({ userId: user.id });
    expect(slots.map((slot) => slot.slotType).sort()).toEqual([
      VAULT_SLOT_TYPE_PASSPHRASE,
      VAULT_SLOT_TYPE_RECOVERY_PHRASE,
    ]);
  });
});
