import { describe, expect, test } from "bun:test";
import { WebAuthnCredential } from "@core/domains/auth/entities/webauthn-credential";
import {
  EntityNotFoundError,
  UnauthorizedError,
  ValidationError,
} from "@core/shared/errors/domain-error";
import {
  CapturingEmailSender,
  createTestAuthServices,
  parseSecret,
  resetTotpStep,
  TEST_WEBAUTHN_CONFIG,
  totpCode,
} from "@tests/auth/helpers";
import { getById, getByUsername } from "@tests/auth/helpers/helpers";
import { wireInMemoryAuth } from "@tests/auth/helpers/wiring";

describe("WebAuthnService", () => {
  test("registerBegin rejects when WebAuthn is not configured", async () => {
    const services = await createTestAuthServices();
    const user = await getByUsername(services.users, "alice");

    await expect(
      services.auth.webauthn.registerBegin(
        { kind: "session", user, sessionId: user.id, authAcr: "aal1", authAmr: "pwd" },
        { password: "password123" }
      )
    ).rejects.toBeInstanceOf(ValidationError);
  });

  test("listCredentials returns an empty list", async () => {
    const services = await createTestAuthServices();
    const user = await getByUsername(services.users, "alice");
    const actor = user;

    const result = await services.auth.webauthn.list(actor);

    expect(result.total).toBe(0);
    expect(result.items).toEqual([]);
  });

  test("deleteCredential rejects unknown credentials", async () => {
    const services = await createTestAuthServices();
    const user = await getByUsername(services.users, "alice");
    const begin = await services.auth.multifactor.beginTotp(
      { kind: "session", user, sessionId: user.id, authAcr: "aal1", authAmr: "pwd" },
      { password: "password123" }
    );
    const secret = parseSecret(begin.uri);
    await services.auth.multifactor.confirmTotp(
      { kind: "session", user, sessionId: user.id, authAcr: "aal1", authAmr: "pwd" },
      totpCode(secret)
    );
    await resetTotpStep(services, "alice");

    const updatedUser = await getById(services.users, user.id);
    const actor = updatedUser;

    await expect(
      services.auth.webauthn.delete(actor, crypto.randomUUID(), {
        totp: totpCode(secret),
      })
    ).rejects.toBeInstanceOf(EntityNotFoundError);
  });

  test("a forged passkey response is a failed proof, counted once, and spends the ceremony", async () => {
    const repos = await createTestAuthServices();
    const { auth } = wireInMemoryAuth(repos, new CapturingEmailSender(), undefined, {
      ...TEST_WEBAUTHN_CONFIG,
      rp: { rpId: "localhost", rpDisplayName: "NetworthDB", rpOrigins: ["http://localhost:3000"] },
    });
    const user = await getByUsername(repos.users, "alice");
    const credentialId = Buffer.from("laptop");
    await repos.webauthnCredentials.create(
      new WebAuthnCredential(
        crypto.randomUUID(),
        user.id,
        credentialId,
        Buffer.alloc(32),
        "none",
        "internal",
        0,
        false,
        false,
        "laptop",
        Buffer.alloc(16),
        new Date()
      )
    );

    const { sessionId } = await auth.webauthn.beginReset(user);
    const proof = {
      webauthnSessionId: sessionId,
      webauthnResponse: { id: credentialId.toString("base64url") },
    };

    await expect(auth.multifactor.verifyProof(user, proof)).rejects.toBeInstanceOf(
      UnauthorizedError
    );
    expect((await getById(repos.users, user.id)).totp.multifactorFailedCount).toBe(1);

    await expect(auth.multifactor.verifyProof(user, proof)).rejects.toBeInstanceOf(ValidationError);
  });

  test("a signed-in user with multifactor can start a passkey check without another proof", async () => {
    const repos = await createTestAuthServices("alice", "password123", "user", true);
    const { auth } = wireInMemoryAuth(repos, new CapturingEmailSender(), undefined, {
      ...TEST_WEBAUTHN_CONFIG,
      rp: { rpId: "localhost", rpDisplayName: "NetworthDB", rpOrigins: ["http://localhost:3000"] },
    });
    const user = await getByUsername(repos.users, "alice");
    await repos.webauthnCredentials.create(
      new WebAuthnCredential(
        crypto.randomUUID(),
        user.id,
        Buffer.from("laptop"),
        Buffer.alloc(32),
        "none",
        "internal",
        0,
        false,
        false,
        "laptop",
        Buffer.alloc(16),
        new Date()
      )
    );

    const begin = await auth.webauthn.loginBegin({
      kind: "session",
      user,
      sessionId: user.id,
      authAcr: "aal2",
      authAmr: "hwk",
    });

    expect(begin.sessionId).toBeTruthy();
    expect(user.totp.multifactorFailedCount).toBe(0);
  });

  test("the passkey list gives the key id that vault passkey slots refer to", async () => {
    const services = await createTestAuthServices();
    const user = await getByUsername(services.users, "alice");
    const credentialId = Buffer.from([0xfa, 0x01, 0x7e]);
    await services.webauthnCredentials.create(
      new WebAuthnCredential(
        crypto.randomUUID(),
        user.id,
        credentialId,
        Buffer.alloc(32),
        "none",
        "usb",
        0,
        false,
        false,
        "key",
        Buffer.alloc(16),
        new Date()
      )
    );

    const { items } = await services.auth.webauthn.list(user);

    expect(items[0]?.credentialId).toBe(credentialId.toString("base64url"));
  });
});
