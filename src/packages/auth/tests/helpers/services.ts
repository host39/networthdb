import { createTotpEngine } from "@auth/crypto/totp";
import { User, Username } from "@core/domains/user/entities/user/index";
import type { Role } from "@core/domains/user/helpers";
import { createPasswordHasher } from "@ndb/auth";
import type { AuthService, PasswordLockout, VaultService } from "@ndb/core";
import { isSessionTokenPair } from "@ndb/core";
import type {
  InMemoryMultifactorChallengeRepository,
  InMemoryRecoveryChallengeRepository,
  InMemoryRecoveryCodeRepository,
  InMemorySessionRepository,
  InMemoryUserRepository,
  InMemoryVaultSlotRepository,
  InMemoryWebAuthnCredentialRepository,
  InMemoryWebAuthnSessionRepository,
} from "@ndb/core/tests";
import { CapturingEmailSender } from "@tests/auth/helpers/email";
import { getByUsername } from "@tests/auth/helpers/helpers";
import { createTestSecurityStores } from "@tests/auth/helpers/security";
import { createInMemoryAuthRepos, wireInMemoryAuth } from "@tests/auth/helpers/wiring";
import { Secret, TOTP } from "otpauth";

export type TestAuthServices = {
  users: InMemoryUserRepository;
  sessions: InMemorySessionRepository;
  challenges: InMemoryMultifactorChallengeRepository;
  recoveryChallenges: InMemoryRecoveryChallengeRepository;
  recoveryCodes: InMemoryRecoveryCodeRepository;
  webauthnCredentials: InMemoryWebAuthnCredentialRepository;
  webauthnSessions: InMemoryWebAuthnSessionRepository;
  vaultSlots: InMemoryVaultSlotRepository;
  emailSender: CapturingEmailSender;
  auth: AuthService;
  vault: VaultService;
  passwordLockout: PasswordLockout;
};

export function totpCode(secretBase32: string): string {
  const totp = new TOTP({
    secret: Secret.fromBase32(secretBase32),
    algorithm: "SHA1",
    digits: 6,
    period: 30,
  });

  return totp.generate();
}

export function parseSecret(uri: string): string {
  const secretMatch = /secret=([A-Z2-7]+)/.exec(uri);
  if (!secretMatch?.[1]) {
    throw new Error("missing secret in uri");
  }

  return secretMatch[1];
}

export async function enrollTotp(
  services: { users: InMemoryUserRepository; auth: AuthService },
  username: string,
  password: string
): Promise<string> {
  const user = await getByUsername(services.users, username);
  const begin = await services.auth.multifactor.beginTotp(
    { kind: "session", user, sessionId: user.id, authAcr: "aal1", authAmr: "pwd" },
    { password }
  );
  const secret = parseSecret(begin.uri);
  await services.auth.multifactor.confirmTotp(
    { kind: "session", user, sessionId: user.id, authAcr: "aal1", authAmr: "pwd" },
    totpCode(secret)
  );

  return secret;
}

export async function createTestAuthServices(
  username = "alice",
  password = "password123",
  role: Role = "user",
  multifactorEnabled = false,
  securityStores = createTestSecurityStores()
): Promise<TestAuthServices> {
  const repos = createInMemoryAuthRepos();
  const emailSender = new CapturingEmailSender();
  const passwordHasher = createPasswordHasher();
  const passwordHash = await passwordHasher.hash(password);

  await repos.users.create(
    new User(
      crypto.randomUUID(),
      Username.parse(username),
      passwordHash,
      role,
      multifactorEnabled,
      new Date()
    )
  );

  const wired = wireInMemoryAuth(repos, emailSender, securityStores);

  return {
    ...repos,
    emailSender,
    ...wired,
  };
}

export async function loginAsSession(
  services: { auth: AuthService },
  username: string,
  password: string
): Promise<string> {
  const result = await services.auth.login(username, password);
  if (!isSessionTokenPair(result)) {
    throw new Error("login returned multifactor challenge");
  }

  return result.sessionToken;
}

export async function resetTotpStep(
  services: { users: InMemoryUserRepository },
  username: string
): Promise<User> {
  const user = await getByUsername(services.users, username);
  const totp = createTotpEngine();
  const saved = user.withTotp(user.totp.withLastStep(totp.currentStep() - 2));
  await services.users.save(saved);
  return saved;
}
