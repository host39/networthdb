import { describe, expect, test } from "bun:test";
import { createTotpEngine } from "@auth/crypto/totp";
import { isSessionTokenPair } from "@core/domains/auth/helpers";
import { UnauthorizedError, ValidationError } from "@core/shared/errors/domain-error";
import { encrypt } from "@ndb/encryption";
import {
  createTestAuthServices,
  enrollTotp,
  parseSecret,
  resetTotpStep,
  TEST_MFA_SECRET,
  totpCode,
} from "@tests/auth/helpers";
import { getByUsername } from "@tests/auth/helpers/helpers";

describe("MultifactorService", () => {
  test("login forks to multifactor_required when multifactor is enabled", async () => {
    const services = await createTestAuthServices("alice", "password123", "user", true);
    const result = await services.auth.login("alice", "password123");

    expect(isSessionTokenPair(result)).toBe(false);
    if (isSessionTokenPair(result)) {
      throw new Error("expected multifactor challenge");
    }

    expect(result.status).toBe("multifactor_required");
    expect(result.methods).toEqual(["totp"]);
    expect(result.multifactorToken).toMatch(/^[0-9a-f]{64}$/);
  });

  test("verifyLoginTotp issues an AAL2 session and consumes the challenge", async () => {
    const services = await createTestAuthServices("alice", "password123", "user", false);
    const secret = await enrollTotp(services, "alice", "password123");

    let user = await getByUsername(services.users, "alice");
    user = await services.users.save(
      user.withTotp(user.totp.withLastStep(createTotpEngine().currentStep() - 2))
    );

    const challenge = await services.auth.login("alice", "password123");
    if (isSessionTokenPair(challenge)) {
      throw new Error("expected multifactor challenge");
    }

    const pair = await services.auth.multifactor.verifyTotp(
      challenge.multifactorToken,
      totpCode(secret)
    );
    const resolved = await services.auth.get(pair.sessionToken);

    expect(resolved.authAcr).toBe("aal2");
    expect(resolved.authAmr).toBe("pwd,otp");
    await expect(
      services.auth.multifactor.verifyTotp(challenge.multifactorToken, totpCode(secret))
    ).rejects.toBeInstanceOf(UnauthorizedError);
  });

  test("beginTotp is idempotent while pending", async () => {
    const services = await createTestAuthServices();
    const user = await getByUsername(services.users, "alice");
    const first = await services.auth.multifactor.beginTotp(
      { kind: "session", user, sessionId: user.id, authAcr: "aal1", authAmr: "pwd" },
      { password: "password123" }
    );
    const second = await services.auth.multifactor.beginTotp(
      { kind: "session", user, sessionId: user.id, authAcr: "aal1", authAmr: "pwd" },
      { password: "password123" }
    );

    expect(first.uri).toBe(second.uri);
  });

  test("beginTotp requires password when multifactor is off", async () => {
    const services = await createTestAuthServices();
    const user = await getByUsername(services.users, "alice");

    await expect(
      services.auth.multifactor.beginTotp(
        { kind: "session", user, sessionId: user.id, authAcr: "aal1", authAmr: "pwd" },
        {}
      )
    ).rejects.toBeInstanceOf(ValidationError);
  });

  test("disableTotp allows local users without role-required multifactor", async () => {
    const services = await createTestAuthServices("alice", "password123", "user", false);
    const secret = await enrollTotp(services, "alice", "password123");

    const login = await services.auth.login("alice", "password123");
    if (isSessionTokenPair(login)) {
      throw new Error("expected multifactor challenge");
    }

    let user = await getByUsername(services.users, "alice");
    user = await services.users.save(
      user.withTotp(user.totp.withLastStep(createTotpEngine().currentStep() - 2))
    );
    const pair = await services.auth.multifactor.verifyTotp(
      login.multifactorToken,
      totpCode(secret)
    );
    const actor = (await services.auth.get(pair.sessionToken)).user;

    user = await getByUsername(services.users, "alice");
    user = await services.users.save(
      user.withTotp(user.totp.withLastStep(createTotpEngine().currentStep() - 2))
    );

    await services.auth.multifactor.disableTotp(actor, "aal2", { totp: totpCode(secret) });
    const updated = await getByUsername(services.users, "alice");
    expect(updated?.multifactorEnabled).toBe(false);
    expect(updated?.totp.hasTotp()).toBe(false);
  });

  test("the authenticator can be removed with a recovery code instead of a code", async () => {
    const services = await createTestAuthServices("rcode", "password123");
    const secret = await enrollTotp(services, "rcode", "password123");
    let user = await resetTotpStep(services, "rcode");
    const [code] = await services.auth.multifactor.generateCodes(user, { totp: totpCode(secret) });
    if (!code) {
      throw new Error("no recovery code generated");
    }

    user = await getByUsername(services.users, "rcode");
    await services.auth.multifactor.disableTotp(user, "aal2", { recoveryCode: code });

    expect((await getByUsername(services.users, "rcode")).totp.hasTotp()).toBe(false);
  });

  test("confirmTotp rejects a code from the previous authenticator during rebind", async () => {
    const services = await createTestAuthServices("rebind", "password123", "user", true);
    const oldSecret = "JBSWY3DPEHPK3PXP";
    const confirmedBlob = encrypt(TEST_MFA_SECRET, Buffer.from(oldSecret, "utf8"));
    let user = await getByUsername(services.users, "rebind");
    user = await services.users.save(
      user.withTotp(
        user.totp.withConfirmed(confirmedBlob, new Date(), createTotpEngine().currentStep() - 2)
      )
    );

    const bearer = {
      kind: "session" as const,
      user,
      sessionId: user.id,
      authAcr: "aal2",
      authAmr: "pwd,otp",
    };

    const begin = await services.auth.multifactor.beginTotp(bearer, { totp: totpCode(oldSecret) });
    await resetTotpStep(services, "rebind");
    const pendingSecret = parseSecret(begin.uri);

    await expect(
      services.auth.multifactor.confirmTotp(bearer, totpCode(oldSecret))
    ).rejects.toThrow("That authentication code is no longer valid.");

    await services.auth.multifactor.confirmTotp(bearer, totpCode(pendingSecret));
  });

  test("a login challenge cannot replace the authenticator on an enrolled account", async () => {
    const services = await createTestAuthServices("enrolled", "password123", "user", true);
    const login = await services.auth.login("enrolled", "password123");
    if (isSessionTokenPair(login)) {
      throw new Error("expected multifactor challenge");
    }

    const bearer = await services.auth.multifactor.resolve(login.multifactorToken);

    await expect(services.auth.multifactor.beginTotp(bearer, {})).rejects.toThrow(
      "Session is invalid or expired."
    );
    await expect(services.auth.multifactor.confirmTotp(bearer, "000000")).rejects.toThrow(
      "Session is invalid or expired."
    );
  });

  test("verifyProof locks the account after repeated wrong step-up codes", async () => {
    const services = await createTestAuthServices("stepup", "password123", "user", false);
    const secret = await enrollTotp(services, "stepup", "password123");
    await resetTotpStep(services, "stepup");

    for (let attempt = 0; attempt < 5; attempt += 1) {
      const user = await getByUsername(services.users, "stepup");
      await expect(services.auth.multifactor.verifyProof(user, { totp: "000000" })).rejects.toThrow(
        UnauthorizedError
      );
    }

    const locked = await getByUsername(services.users, "stepup");
    expect(locked.totp.isLocked()).toBe(true);
    await expect(
      services.auth.multifactor.verifyProof(locked, { totp: totpCode(secret) })
    ).rejects.toThrow(UnauthorizedError);
  });

  test("two concurrent logins with the same code yield one session", async () => {
    const services = await createTestAuthServices("racer", "password123", "user", false);
    const secret = await enrollTotp(services, "racer", "password123");
    await resetTotpStep(services, "racer");

    const login = await services.auth.login("racer", "password123");
    if (isSessionTokenPair(login)) {
      throw new Error("expected multifactor challenge");
    }

    const code = totpCode(secret);
    const results = await Promise.allSettled([
      services.auth.multifactor.verifyTotp(login.multifactorToken, code),
      services.auth.multifactor.verifyTotp(login.multifactorToken, code),
    ]);

    expect(results.filter((result) => result.status === "fulfilled")).toHaveLength(1);
  });

  test("parallel wrong codes all count, so the account locks", async () => {
    const services = await createTestAuthServices("burst", "password123", "user", false);
    await enrollTotp(services, "burst", "password123");
    await resetTotpStep(services, "burst");
    const user = await getByUsername(services.users, "burst");

    // Every attempt starts from the same, unlocked copy of the user.
    await Promise.allSettled(
      Array.from({ length: 8 }, () =>
        services.auth.multifactor.verifyProof(user, { totp: "000000" })
      )
    );

    const after = await getByUsername(services.users, "burst");
    expect(after.totp.multifactorFailedCount).toBe(8);
    expect(after.totp.isLocked()).toBe(true);
  });

  test("a reused code is rejected without counting as a failure", async () => {
    const services = await createTestAuthServices("twice", "password123", "user", false);
    const secret = await enrollTotp(services, "twice", "password123");
    await resetTotpStep(services, "twice");
    const code = totpCode(secret);

    await services.auth.multifactor.verifyProof(await getByUsername(services.users, "twice"), {
      totp: code,
    });
    await expect(
      services.auth.multifactor.verifyProof(await getByUsername(services.users, "twice"), {
        totp: code,
      })
    ).rejects.toThrow("already used");

    const after = await getByUsername(services.users, "twice");
    expect(after.totp.multifactorFailedCount).toBe(0);
  });

  test("a correct code is refused once the account is locked", async () => {
    const services = await createTestAuthServices("latecomer", "password123", "user", false);
    const secret = await enrollTotp(services, "latecomer", "password123");
    await resetTotpStep(services, "latecomer");
    const login = await services.auth.login("latecomer", "password123");
    if (isSessionTokenPair(login)) {
      throw new Error("expected multifactor challenge");
    }

    // The account is locked after the challenge was issued, as a parallel attacker would do.
    const user = await getByUsername(services.users, "latecomer");
    await services.users.save(
      user.withTotp(user.totp.withFailure(5, new Date(Date.now() + 60_000)))
    );

    await expect(
      services.auth.multifactor.verifyTotp(login.multifactorToken, totpCode(secret))
    ).rejects.toThrow(UnauthorizedError);
  });
});
