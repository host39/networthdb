import type { AppEnv } from "@core/domains/auth/constants";
import {
  generateRecoveryCodes,
  hashRecoveryCode,
} from "@core/domains/auth/embedded/recovery-codes";
import { MultifactorChallenge } from "@core/domains/auth/entities/multifactor-challenge";
import { RecoveryCode } from "@core/domains/auth/entities/recovery-code";
import type {
  MultifactorChallengeResponse,
  MultifactorMethod,
  MultifactorProofInput,
  PublicMultifactorState,
  SessionTokenPair,
} from "@core/domains/auth/helpers";
import { assertAal2, recoveryCodeAuth, totpAuth } from "@core/domains/auth/helpers";
import type { MultifactorChallengeRepository } from "@core/domains/auth/repositories/multifactor-challenge-repository";
import type { RecoveryCodeRepository } from "@core/domains/auth/repositories/recovery-code-repository";
import type { WebAuthnCredentialRepository } from "@core/domains/auth/repositories/webauthn-credential-repository";
import type { SessionLifecycle } from "@core/domains/auth/services/session-lifecycle";
import type { User } from "@core/domains/user/entities/user/index";
import type { Role } from "@core/domains/user/helpers";
import type { UserRepository } from "@core/domains/user/repositories/user-repository";
import type { PasswordHasher, SecretBox, TokenDigest, TotpEngine } from "@core/ports/auth";
import {
  SessionExpiredError,
  UnauthorizedError,
  ValidationError,
} from "@core/shared/errors/domain-error";
import { findFirst } from "@core/shared/query";

export type MultifactorServiceConfig = {
  mfaTotpSkew: number;
  mfaMaxFailures: number;
  mfaRequiredRoles: Role[];
  ttl: {
    challenge: number;
    lockout: number;
  };
  appEnv: AppEnv;
};

export type ResolvedMultifactorBearer =
  | { kind: "session"; user: User; sessionId: string; authAcr: string; authAmr: string }
  | { kind: "challenge"; user: User; challengeId: string };

type WebAuthnProofVerifier = (
  user: User,
  sessionId: string,
  response: Record<string, unknown>
) => Promise<void>;

function roleNeedsMfa(role: Role, requiredRoles: Role[], appEnv: AppEnv): boolean {
  if (requiredRoles.length > 0) {
    return requiredRoles.includes(role);
  }

  return appEnv === "production";
}

function needsMultifactorChallenge(user: User, multifactorRequiredForRole: boolean): boolean {
  if (user.multifactorEnabled) {
    return true;
  }

  return multifactorRequiredForRole;
}

function countProofFields(input: MultifactorProofInput): number {
  let count = 0;
  if (input.totp) count += 1;
  if (input.recoveryCode) count += 1;
  if (input.webauthnSessionId && input.webauthnResponse) count += 1;
  return count;
}

const INVALID_PROOF = "Invalid username or password.";

// A genuine code whose time step was already spent (a quick second action, a double submit).
// Rejected, but not counted toward lockout: the user did not guess wrong.
class CodeReusedError extends UnauthorizedError {
  constructor() {
    super("That code was already used. Wait for the next one.");
  }
}

// A login challenge proves the password only. It may enroll a first factor, but must never add or
// replace one on an account that already has multifactor, or the password alone would bypass it.
export function assertCanEnroll(bearer: ResolvedMultifactorBearer): void {
  if (bearer.kind === "challenge" && bearer.user.multifactorEnabled) {
    throw new UnauthorizedError("Session is invalid or expired.");
  }
}

export class MultifactorService {
  private webauthnProofVerifier: WebAuthnProofVerifier | null = null;

  constructor(
    private readonly users: UserRepository,
    private readonly sessions: SessionLifecycle,
    private readonly challenges: MultifactorChallengeRepository,
    private readonly recoveryCodes: RecoveryCodeRepository,
    private readonly webauthnCredentials: WebAuthnCredentialRepository,
    private readonly password: PasswordHasher,
    private readonly totp: TotpEngine,
    private readonly secrets: SecretBox,
    private readonly tokens: TokenDigest,
    private readonly config: MultifactorServiceConfig
  ) {}

  setWebAuthnProofVerifier(verifier: WebAuthnProofVerifier): void {
    this.webauthnProofVerifier = verifier;
  }

  async createChallenge(user: User): Promise<MultifactorChallengeResponse> {
    if (user.totp.isLocked()) {
      throw new UnauthorizedError("Invalid username or password.");
    }

    const enrollment =
      roleNeedsMfa(user.role, this.config.mfaRequiredRoles, this.config.appEnv) &&
      !user.multifactorEnabled;

    const { token, expiresIn } = await this._issueChallenge(user.id);
    const methods = await this._buildLoginMethods(user, enrollment);

    return {
      status: enrollment ? "multifactor_enrollment_required" : "multifactor_required",
      multifactorToken: token,
      expiresIn,
      methods,
    };
  }

  needsAfterLogin(user: User): boolean {
    const roleRequired = roleNeedsMfa(user.role, this.config.mfaRequiredRoles, this.config.appEnv);
    return needsMultifactorChallenge(user, roleRequired);
  }

  requiresEnrollment(role: Role): boolean {
    return roleNeedsMfa(role, this.config.mfaRequiredRoles, this.config.appEnv);
  }

  // Recovery resets the sign-in factors. A passkey that just proved the recovery is still in the
  // owner's hands, so it stays and keeps multifactor on; every other factor goes.
  async clear(user: User, kept: Buffer | null): Promise<User> {
    const credentials = await this.webauthnCredentials.findByFilters({ userId: user.id });
    for (const credential of credentials) {
      if (!kept?.equals(credential.credentialId)) {
        await this.webauthnCredentials.delete({ id: credential.id });
      }
    }
    await this.recoveryCodes.delete({ userId: user.id });
    return this.users.save(
      user.withTotp(user.totp.cleared()).withMultifactorEnabled(kept !== null)
    );
  }

  async buildState(user: User): Promise<PublicMultifactorState> {
    const [webauthnCount, unusedRecovery] = await Promise.all([
      this.webauthnCredentials.aggregate({ userId: user.id }),
      this.recoveryCodes.aggregate({ userId: user.id, unused: true }),
    ]);
    const methods: string[] = [];

    if (user.totp.hasTotp()) {
      methods.push("totp");
    }
    if (webauthnCount > 0) {
      methods.push("webauthn");
    }

    return {
      multifactorMethods: methods,
      recoveryCodesEnabled: unusedRecovery > 0,
    };
  }

  async resolve(token: string): Promise<ResolvedMultifactorBearer> {
    const session = await this.sessions.findValidSession(token);
    if (session) {
      const user = await this.users.findById(session.userId);
      if (!user) {
        throw new SessionExpiredError();
      }

      return {
        kind: "session",
        user,
        sessionId: session.id,
        authAcr: session.authAcr,
        authAmr: session.authAmr,
      };
    }

    const challenge = await findFirst(this.challenges.findByFilters.bind(this.challenges), {
      tokenHash: this.tokens.sha256Hex(token),
    });
    if (!challenge?.isValid()) {
      throw new SessionExpiredError();
    }

    const user = await this.users.findById(challenge.userId);
    if (!user) {
      throw new SessionExpiredError();
    }

    return {
      kind: "challenge",
      user,
      challengeId: challenge.id,
    };
  }

  async verifyTotp(multifactorToken: string, code: string): Promise<SessionTokenPair> {
    const bearer = await this.resolve(multifactorToken);
    if (bearer.kind !== "challenge") {
      throw new UnauthorizedError("Session is invalid or expired.");
    }

    const user = bearer.user;
    if (user.totp.isLocked()) {
      throw new UnauthorizedError("Invalid username or password.");
    }

    if (!user.totp.hasTotp()) {
      throw new UnauthorizedError("Invalid username or password.");
    }

    const secret = this._decryptConfirmedSecret(user);
    const result = this.totp.validate(
      secret,
      code,
      this.config.mfaTotpSkew,
      user.totp.totpLastStep
    );
    if (!result.valid) {
      if (!result.reused) {
        await this._recordLoginFailure(user);
      }
      throw new UnauthorizedError("Invalid username or password.");
    }

    if (!(await this.users.claimTotpStep(user.id, result.step))) {
      throw new UnauthorizedError("Invalid username or password.");
    }
    await this._clearFailures(user.id);
    await this.claimChallenge(bearer.challengeId);
    await this.sessions.revoke({ userId: user.id });

    return this.sessions.issue(user.id, totpAuth());
  }

  async verifyRecoveryCode(multifactorToken: string, code: string): Promise<SessionTokenPair> {
    const bearer = await this.resolve(multifactorToken);
    if (bearer.kind !== "challenge") {
      throw new UnauthorizedError("Session is invalid or expired.");
    }

    const user = bearer.user;
    if (user.totp.isLocked()) {
      throw new UnauthorizedError("Invalid username or password.");
    }

    const stored = await findFirst(this.recoveryCodes.findByFilters.bind(this.recoveryCodes), {
      userId: user.id,
      codeHash: hashRecoveryCode(this.tokens, code),
      unused: true,
    });
    if (!stored) {
      await this._recordLoginFailure(user);
      throw new UnauthorizedError("Invalid username or password.");
    }

    // Lock check first, so a locked account does not burn one of its few recovery codes.
    await this._clearFailures(user.id);
    await this._claimRecoveryCode(stored.id);
    await this.claimChallenge(bearer.challengeId);
    await this.sessions.revoke({ userId: user.id });

    return this.sessions.issue(user.id, recoveryCodeAuth());
  }

  async generateCodes(user: User, proof: MultifactorProofInput): Promise<string[]> {
    if (!user.multifactorEnabled) {
      throw new ValidationError("Multifactor authentication is not enabled.");
    }

    const stored = await this._get(user.id);
    await this.verifyProof(stored, proof);

    const generated = generateRecoveryCodes(this.tokens);
    await this.recoveryCodes.delete({ userId: stored.id });
    const now = new Date();
    await this.recoveryCodes.create(
      generated.hashes.map((hash) => new RecoveryCode(crypto.randomUUID(), stored.id, hash, now))
    );
    await this.sessions.revoke({ userId: stored.id });

    return generated.plain;
  }

  async clearCodes(user: User, proof: MultifactorProofInput): Promise<void> {
    const stored = await this._get(user.id);
    await this.verifyProof(stored, proof);

    const unused = await this.recoveryCodes.aggregate({ userId: stored.id, unused: true });
    if (unused === 0) {
      throw new ValidationError("Recovery codes are not enrolled.");
    }

    await this.recoveryCodes.delete({ userId: stored.id });
    await this.sessions.revoke({ userId: stored.id });
  }

  // Step-up proofs count toward the same lockout as login, or a session holder could guess codes
  // without limit.
  async verifyProof(user: User, input: MultifactorProofInput): Promise<void> {
    if (countProofFields(input) !== 1) {
      throw new ValidationError("Invalid proof count.");
    }
    if (user.totp.isLocked()) {
      throw new UnauthorizedError("Invalid username or password.");
    }

    try {
      await this._checkProof(user, input);
    } catch (error) {
      if (error instanceof UnauthorizedError && !(error instanceof CodeReusedError)) {
        await this._recordLoginFailure(user);
      }
      throw error;
    }
  }

  private async _checkProof(user: User, input: MultifactorProofInput): Promise<void> {
    if (input.totp) {
      const secret = this._decryptConfirmedSecret(user);
      const result = this.totp.validate(
        secret,
        input.totp,
        this.config.mfaTotpSkew,
        user.totp.totpLastStep
      );
      if (!result.valid) {
        throw result.reused ? new CodeReusedError() : new UnauthorizedError(INVALID_PROOF);
      }

      if (!(await this.users.claimTotpStep(user.id, result.step))) {
        throw new CodeReusedError();
      }
      return;
    }

    if (input.recoveryCode) {
      const stored = await findFirst(this.recoveryCodes.findByFilters.bind(this.recoveryCodes), {
        userId: user.id,
        codeHash: hashRecoveryCode(this.tokens, input.recoveryCode),
        unused: true,
      });
      if (!stored) {
        throw new UnauthorizedError("Invalid username or password.");
      }

      await this._claimRecoveryCode(stored.id);
      return;
    }

    if (input.webauthnSessionId && input.webauthnResponse) {
      if (!this.webauthnProofVerifier) {
        throw new ValidationError("Passkeys are not configured.");
      }

      await this.webauthnProofVerifier(user, input.webauthnSessionId, input.webauthnResponse);
      return;
    }

    throw new ValidationError("A proof is required.");
  }

  // A single conditional UPDATE both checks and spends the token, so two concurrent requests
  // cannot both use it.
  async claimChallenge(challengeId: string): Promise<void> {
    const claimed = await this.challenges.update(
      { id: challengeId, unused: true },
      { usedAt: new Date() }
    );
    if (claimed.length === 0) {
      throw new UnauthorizedError("Session is invalid or expired.");
    }
  }

  private async _claimRecoveryCode(codeId: string): Promise<void> {
    const claimed = await this.recoveryCodes.update(
      { id: codeId, unused: true },
      { usedAt: new Date() }
    );
    if (claimed.length === 0) {
      throw new UnauthorizedError("Invalid username or password.");
    }
  }

  async recordFailure(user: User): Promise<void> {
    await this._recordLoginFailure(user);
  }

  async clearFailures(userId: string): Promise<void> {
    await this._clearFailures(userId);
  }

  async beginTotp(
    bearer: ResolvedMultifactorBearer,
    input: MultifactorProofInput
  ): Promise<{ uri: string }> {
    assertCanEnroll(bearer);
    await this.requireStepUp(bearer, input);
    const user = await this._get(bearer.user.id);

    if (user.totp.hasPending()) {
      const secret = this._decryptPendingSecret(user);
      return { uri: this.totp.provisioningUri(user.username.toString(), secret) };
    }

    const generated = this.totp.generateSecret(user.username.toString());
    const pendingBlob = this.secrets.encrypt(generated.secret);
    await this.users.save(user.withTotp(user.totp.withPending(pendingBlob)));

    return { uri: generated.uri };
  }

  async confirmTotp(bearer: ResolvedMultifactorBearer, code: string): Promise<SessionTokenPair> {
    assertCanEnroll(bearer);
    const user = await this._get(bearer.user.id);
    if (!user.totp.hasPending()) {
      throw new ValidationError("TOTP enrollment has not started.");
    }

    const pendingSecret = this._decryptPendingSecret(user);
    const result = this.totp.validate(pendingSecret, code, this.config.mfaTotpSkew, null);
    if (!result.valid && user.totp.hasTotp()) {
      const enrolledSecret = this._decryptConfirmedSecret(user);
      const enrolled = this.totp.validate(
        enrolledSecret,
        code,
        this.config.mfaTotpSkew,
        user.totp.totpLastStep
      );
      if (enrolled.valid) {
        throw new UnauthorizedError("That authentication code is no longer valid.");
      }
    }

    if (!result.valid) {
      throw new UnauthorizedError("That authentication code is invalid.");
    }

    const confirmedBlob = this.secrets.encrypt(pendingSecret);
    const confirmedAt = new Date();
    const saved = await this.users.save(
      user
        .withMultifactorEnabled(true)
        .withTotp(user.totp.withConfirmed(confirmedBlob, confirmedAt, result.step))
    );

    if (bearer.kind === "challenge") {
      await this.claimChallenge(bearer.challengeId);
    }

    await this.sessions.revoke({ userId: saved.id });
    return this.sessions.issue(saved.id, totpAuth());
  }

  async disableTotp(user: User, authAcr: string, proof: MultifactorProofInput): Promise<void> {
    assertAal2(user.multifactorEnabled, authAcr);
    const stored = await this._get(user.id);
    if (!stored.totp.hasTotp()) {
      throw new ValidationError("TOTP enrollment has not started.");
    }

    // Any second factor will do, as for every other removal; wrong ones count toward lockout.
    await this.verifyProof(stored, proof);

    const webauthnCount = await this.webauthnCredentials.aggregate({ userId: stored.id });
    const roleRequired = roleNeedsMfa(
      stored.role,
      this.config.mfaRequiredRoles,
      this.config.appEnv
    );
    if (webauthnCount === 0 && roleRequired) {
      throw new ValidationError("Cannot disable the last authentication method.");
    }

    const enabled = webauthnCount > 0;
    const saved = await this.users.save(
      stored.withMultifactorEnabled(enabled).withTotp(stored.totp.cleared())
    );
    await this._clearRecoveryIfNoPrimary(saved, false, webauthnCount);
    await this.sessions.revoke({ userId: saved.id });
  }

  private async _clearRecoveryIfNoPrimary(
    user: User,
    hasTotp: boolean,
    webauthnCount: number
  ): Promise<void> {
    if (!hasTotp && webauthnCount === 0) {
      await this.recoveryCodes.delete({ userId: user.id });
    }
  }

  private async _buildLoginMethods(user: User, enrollment: boolean): Promise<MultifactorMethod[]> {
    if (enrollment) {
      return ["totp", "webauthn"];
    }

    const methods: MultifactorMethod[] = [];
    if (user.totp.hasTotp()) {
      methods.push("totp");
    }

    const [webauthnCount, unusedRecovery] = await Promise.all([
      this.webauthnCredentials.aggregate({ userId: user.id }),
      this.recoveryCodes.aggregate({ userId: user.id, unused: true }),
    ]);
    if (webauthnCount > 0) {
      methods.push("webauthn");
    }
    if (unusedRecovery > 0) {
      methods.push("recovery");
    }

    if (user.multifactorEnabled && methods.length === 0) {
      methods.push("totp");
    }

    return methods;
  }

  private async _issueChallenge(userId: string): Promise<{ token: string; expiresIn: number }> {
    const token = this.tokens.randomHex(32);
    const now = new Date();
    const challenge = new MultifactorChallenge(
      crypto.randomUUID(),
      userId,
      this.tokens.sha256Hex(token),
      new Date(now.getTime() + this.config.ttl.challenge),
      now
    );
    await this.challenges.create(challenge);

    return {
      token,
      expiresIn: Math.floor(this.config.ttl.challenge / 1000),
    };
  }

  private _decryptConfirmedSecret(user: User): string {
    if (!user.totp.totpSecret) {
      throw new ValidationError("TOTP enrollment has not started.");
    }

    return this.secrets.decrypt(user.totp.totpSecret);
  }

  private _decryptPendingSecret(user: User): string {
    if (!user.totp.totpPending) {
      throw new ValidationError("TOTP enrollment has not started.");
    }

    return this.secrets.decrypt(user.totp.totpPending);
  }

  async requireStepUp(
    bearer: ResolvedMultifactorBearer,
    input: MultifactorProofInput
  ): Promise<void> {
    const user = bearer.user;

    if (bearer.kind === "challenge") {
      return;
    }

    if (!user.multifactorEnabled) {
      if (!input.password) {
        throw new ValidationError("Password is required.", {
          field: "password",
        });
      }

      const valid = await this.password.verify(input.password, user.passwordHash);
      if (!valid) {
        throw new UnauthorizedError("Invalid username or password.");
      }

      return;
    }

    await this.verifyProof(user, input);
  }

  private async _recordLoginFailure(user: User): Promise<void> {
    await this.users.recordMfaFailure(
      user.id,
      this.config.mfaMaxFailures,
      new Date(Date.now() + this.config.ttl.lockout)
    );
  }

  // The lock is re-checked here, in the database, because the caller's copy of the user was
  // loaded before the attempt and a parallel attempt may have locked the account since.
  private async _clearFailures(userId: string): Promise<void> {
    if (!(await this.users.clearMfaFailures(userId))) {
      throw new UnauthorizedError(INVALID_PROOF);
    }
  }

  private async _get(userId: string): Promise<User> {
    const user = await this.users.findById(userId);
    if (!user) {
      throw new UnauthorizedError("Session is invalid or expired.");
    }

    return user;
  }
}
