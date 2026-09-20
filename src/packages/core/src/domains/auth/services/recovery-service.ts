import type { AppEnv } from "@core/domains/auth/constants";
import { RECOVERY_KIND_ADVANCED, RECOVERY_KIND_PASSWORD_RESET } from "@core/domains/auth/constants";
import {
  dummyEmailCheck,
  hashRecoveryEmail,
  verifyRecoveryEmail,
} from "@core/domains/auth/embedded/recovery-email";
import {
  generateRecoveryToken,
  hashRecoverySecret,
} from "@core/domains/auth/embedded/recovery-token";
import { RecoveryChallenge } from "@core/domains/auth/entities/recovery-challenge";
import { RecoveryEmail } from "@core/domains/auth/entities/recovery-email";
import {
  assertAal2,
  type MultifactorChallengeResponse,
  type MultifactorProofInput,
} from "@core/domains/auth/helpers";
import type { RecoveryChallengeRepository } from "@core/domains/auth/repositories/recovery-challenge-repository";
import type { MultifactorService } from "@core/domains/auth/services/multifactor-service";
import type { SessionLifecycle } from "@core/domains/auth/services/session-lifecycle";
import type {
  WebAuthnBeginResponse,
  WebAuthnService,
} from "@core/domains/auth/services/webauthn-service";
import type { User } from "@core/domains/user/entities/user/index";
import { Username } from "@core/domains/user/entities/user/index";
import { Password } from "@core/domains/user/entities/user/password";
import type { UserRepository } from "@core/domains/user/repositories/user-repository";
import { VAULT_SLOT_TYPE_PASSPHRASE } from "@core/domains/user/vault/constants";
import type { VaultService } from "@core/domains/user/vault/services/vault-service";
import type { VaultSlotPublic } from "@core/domains/user/vault/types";
import type { PasswordHasher, TokenDigest } from "@core/ports/auth";
import type { EmailSender } from "@core/ports/email";
import { UnauthorizedError, ValidationError } from "@core/shared/errors/domain-error";
import { findFirst } from "@core/shared/query";

type RecoveryKind = typeof RECOVERY_KIND_PASSWORD_RESET | typeof RECOVERY_KIND_ADVANCED;

// What differs between the two emailed-link flows; everything else is shared.
const FLOWS: Record<
  RecoveryKind,
  { path: string; ttl: "password" | "advanced"; subject: string; intro: string[] }
> = {
  [RECOVERY_KIND_PASSWORD_RESET]: {
    path: "password",
    ttl: "password",
    subject: "Password reset request",
    intro: [
      "A password reset was requested for your account.",
      "",
      "Open this link to reset your password (multi-factor sign-in required):",
    ],
  },
  [RECOVERY_KIND_ADVANCED]: {
    path: "advanced",
    ttl: "advanced",
    subject: "Advanced recovery request",
    intro: [
      "Advanced account recovery was requested for your account.",
      "",
      "Open this link to complete recovery:",
    ],
  },
};

const RECOVERY_GENERIC_OK =
  "if an account exists and recovery email is configured, instructions have been sent";

export type RecoveryServiceConfig = {
  appEnv: AppEnv;
  recoveryAppBaseUrl: string | null;
  ttl: {
    password: number;
    advanced: number;
  };
};

type PasswordResetCompleteInput = {
  token: string;
  newPassword: string;
  multifactorProof: MultifactorProofInput;
};

export type AdvancedRecoveryContext = {
  vault: {
    initialize: boolean;
    recoveryMethods: string[];
    slots: VaultSlotPublic[];
  };
};

type AdvancedRecoveryCompleteInput = {
  token: string;
  newPassword: string;
  /** Derived in the browser from the recovery phrase; see `VaultService.verifyPhrase`. */
  phraseVerifier?: string;
  webauthnSessionId?: string;
  webauthnResponse?: Record<string, unknown>;
};

export class RecoveryService {
  constructor(
    private readonly users: UserRepository,
    private readonly sessions: SessionLifecycle,
    private readonly challenges: RecoveryChallengeRepository,
    private readonly multifactorService: MultifactorService,
    private readonly webauthnService: WebAuthnService,
    private readonly vaultService: VaultService,
    private readonly emailSender: EmailSender,
    private readonly password: PasswordHasher,
    private readonly tokens: TokenDigest,
    private readonly config: RecoveryServiceConfig
  ) {}

  // The recovery email can start account recovery, so changing it needs the same assurance as
  // signing in: the password, plus a multifactor session when the account has multifactor.
  async updateEmail(
    userId: string,
    authAcr: string,
    password: string,
    email: string
  ): Promise<void> {
    const user = await this._get(userId);
    const recoveryEmail = RecoveryEmail.parse(email);
    assertAal2(user.multifactorEnabled, authAcr);
    await this._requireCurrentPassword(user, password);

    const hash = await hashRecoveryEmail(this.password, recoveryEmail.toString());
    const now = new Date();
    await this.users.save(user.withRecoveryEmail(hash, now));
  }

  async deleteEmail(userId: string, authAcr: string, password: string): Promise<void> {
    const user = await this._get(userId);
    assertAal2(user.multifactorEnabled, authAcr);
    await this._requireCurrentPassword(user, password);
    await this.users.save(user.clearRecoveryEmail());
  }

  async beginReset(username: string, email: string): Promise<{ message: string }> {
    return this._beginByEmail(username, email, {
      requireMultifactorEnabled: true,
      startChallenge: (user, email) =>
        this._startChallenge(RECOVERY_KIND_PASSWORD_RESET, user, email),
    });
  }

  async beginAdvanced(username: string, email: string): Promise<{ message: string }> {
    return this._beginByEmail(username, email, {
      requireMultifactorEnabled: false,
      extraEligible: async (user) => (await this.vaultService.recoveryMethods(user.id)).length > 0,
      startChallenge: (user, email) => this._startChallenge(RECOVERY_KIND_ADVANCED, user, email),
    });
  }

  async getContext(tokenPlain: string): Promise<AdvancedRecoveryContext> {
    const { user } = await this._resolveToken(RECOVERY_KIND_ADVANCED, tokenPlain);
    const [state, recoveryMethods] = await Promise.all([
      this.vaultService.get(user.id),
      this.vaultService.recoveryMethods(user.id),
    ]);

    return {
      vault: {
        initialize: state.vaultInitialized,
        recoveryMethods,
        // The link holder is not yet proven to be the owner: hand out only the slots recovery
        // uses, never the passphrase slot, whose wrap could be guessed offline.
        slots: state.vaultSlots.filter((slot) => slot.slotType !== VAULT_SLOT_TYPE_PASSPHRASE),
      },
    };
  }

  async beginResetWebAuthn(tokenPlain: string): Promise<WebAuthnBeginResponse> {
    const { user } = await this._resolveToken(RECOVERY_KIND_PASSWORD_RESET, tokenPlain);
    return this.webauthnService.beginReset(user);
  }

  async beginAdvancedWebAuthn(tokenPlain: string): Promise<WebAuthnBeginResponse> {
    const { user } = await this._resolveToken(RECOVERY_KIND_ADVANCED, tokenPlain);
    const slots = await this.vaultService.list(user.id);
    return this.webauthnService.beginAdvanced(user, slots);
  }

  async completeReset(input: PasswordResetCompleteInput): Promise<void> {
    const token = input.token.trim();
    const newPassword = input.newPassword;

    const parsedPassword = Password.parse(newPassword, this.config.appEnv);

    const { user, challenge } = await this._resolveToken(RECOVERY_KIND_PASSWORD_RESET, token);

    await this.multifactorService.verifyProof(user, input.multifactorProof);
    await this._claim(challenge.id);

    const refreshed = await this.users.findById(user.id);
    if (!refreshed) {
      throw new ValidationError("Recovery token has expired.");
    }

    const passwordHash = await this.password.hash(parsedPassword.toString());
    const updated = await this.users.save(
      refreshed.withPasswordHash(passwordHash).withTotp(refreshed.totp.withResetFailures())
    );
    await this.sessions.revoke({ userId: updated.id });
  }

  async completeAdvanced(
    input: AdvancedRecoveryCompleteInput
  ): Promise<MultifactorChallengeResponse | null> {
    const token = input.token.trim();
    const newPassword = input.newPassword;

    const parsedPassword = Password.parse(newPassword, this.config.appEnv);

    const { user, challenge } = await this._resolveToken(RECOVERY_KIND_ADVANCED, token);
    const passkey = await this._verifyAdvancedProof(user, input);
    await this._claim(challenge.id);

    const cleared = await this.multifactorService.clear(user, passkey);
    await this.vaultService.pruneSlots(user.id);
    const passwordHash = await this.password.hash(parsedPassword.toString());
    const updated = await this.users.save(
      cleared.withPasswordHash(passwordHash).withTotp(cleared.totp.withResetFailures())
    );

    await this.sessions.revoke({ userId: updated.id });

    if (updated.multifactorEnabled || !this.multifactorService.requiresEnrollment(updated.role)) {
      return null;
    }
    return this.multifactorService.createChallenge(updated);
  }

  // Spends the emailed token in one conditional UPDATE before any account change, so a link
  // cannot be replayed or used twice at once.
  private async _claim(challengeId: string): Promise<void> {
    const claimed = await this.challenges.update(
      { id: challengeId, active: true },
      { usedAt: new Date() }
    );
    if (claimed.length === 0) {
      throw new ValidationError("Recovery token has expired.");
    }
  }

  // The emailed link alone must not reset an account: it also takes something only the owner
  // holds, and that the server can check. Returns the passkey that proved it, if one did.
  private async _verifyAdvancedProof(
    user: User,
    input: AdvancedRecoveryCompleteInput
  ): Promise<Buffer | null> {
    if (input.phraseVerifier) {
      if (!(await this.vaultService.verifyPhrase(user.id, input.phraseVerifier))) {
        throw new UnauthorizedError("Recovery proof is invalid.");
      }
      return null;
    }

    if (!input.webauthnSessionId || !input.webauthnResponse) {
      throw new ValidationError("A recovery phrase or passkey is required.");
    }

    const credentialId = await this.webauthnService.verifyReturningCredential(
      user,
      input.webauthnSessionId,
      input.webauthnResponse
    );
    const slots = await this.vaultService.list(user.id);
    if (!this.vaultService.matchesPrfCredential(slots, credentialId)) {
      throw new UnauthorizedError("Recovery proof is invalid.");
    }
    return credentialId;
  }

  private async _beginByEmail(
    username: string,
    email: string,
    options: {
      requireMultifactorEnabled: boolean;
      extraEligible?: (user: User) => Promise<boolean>;
      startChallenge: (user: User, email: string) => Promise<void>;
    }
  ): Promise<{ message: string }> {
    const parsedUsername = Username.parse(username);
    const normalizedEmail = email.trim().toLowerCase();

    const user = await findFirst(this.users.findByFilters.bind(this.users), {
      username: parsedUsername,
    });
    if (!user || !this._isEligible(user, options.requireMultifactorEnabled)) {
      await dummyEmailCheck(this.password, normalizedEmail);
      return { message: RECOVERY_GENERIC_OK };
    }

    await this._tryStartChallenge(user, normalizedEmail, options);
    return { message: RECOVERY_GENERIC_OK };
  }

  private _isEligible(user: User, requireMultifactorEnabled: boolean): boolean {
    if (!user.hasRecoveryEmail() || !user.recoveryEmailHash) {
      return false;
    }

    if (requireMultifactorEnabled && !user.multifactorEnabled) {
      return false;
    }

    return true;
  }

  private async _tryStartChallenge(
    user: User,
    email: string,
    options: {
      extraEligible?: (user: User) => Promise<boolean>;
      startChallenge: (user: User, email: string) => Promise<void>;
    }
  ): Promise<void> {
    if (!user.recoveryEmailHash) {
      await dummyEmailCheck(this.password, email);
      return;
    }

    const match = await verifyRecoveryEmail(this.password, email, user.recoveryEmailHash);
    if (!match) {
      await dummyEmailCheck(this.password, email);
      return;
    }

    let canStart = true;
    if (options.extraEligible) {
      canStart = await options.extraEligible(user);
    }

    if (!canStart) {
      await dummyEmailCheck(this.password, email);
      return;
    }

    try {
      await options.startChallenge(user, email);
    } catch {
      // Persistence failures must not change the public begin response.
    }
  }

  private async _resolveToken(
    kind: RecoveryKind,
    tokenPlain: string
  ): Promise<{ user: User; challenge: RecoveryChallenge }> {
    const token = tokenPlain.trim();
    if (token.length === 0) {
      throw new ValidationError("Recovery token has expired.");
    }

    const challenge = await findFirst(this.challenges.findByFilters.bind(this.challenges), {
      kind,
      secretHash: hashRecoverySecret(this.tokens, token),
      active: true,
    });
    if (!challenge) {
      throw new ValidationError("Recovery token has expired.");
    }

    const user = await this.users.findById(challenge.userId);
    if (!user) {
      throw new ValidationError("Recovery token has expired.");
    }

    return { user, challenge };
  }

  private async _startChallenge(kind: RecoveryKind, user: User, to: string): Promise<void> {
    const flow = FLOWS[kind];
    const plain = generateRecoveryToken(this.tokens);
    const now = new Date();

    await this.challenges.update({ userId: user.id, kind, active: true }, { usedAt: now });
    await this.challenges.create(
      new RecoveryChallenge(
        crypto.randomUUID(),
        user.id,
        kind,
        hashRecoverySecret(this.tokens, plain),
        new Date(now.getTime() + this.config.ttl[flow.ttl]),
        now
      )
    );

    // Without the web app's address there is no link to give, only the token to paste.
    const base = this.config.recoveryAppBaseUrl;
    const body = [
      ...(base
        ? [...flow.intro, `${base}/recovery/${flow.path}#token=${plain}`]
        : ["Paste this token on the recovery page:", plain]),
      "",
      "If you did not request this, ignore this email.",
    ].join("\n");

    try {
      await this.emailSender.sendEmail({ to: [to], subject: flow.subject, body });
    } catch {
      // Delivery failures must not change the public begin response; the sender logs them.
    }
  }

  private async _requireCurrentPassword(user: User, password: string): Promise<void> {
    if (password.length === 0) {
      throw new ValidationError("Password is required.", {
        field: "password",
      });
    }

    const valid = await this.password.verify(password, user.passwordHash);
    if (!valid) {
      throw new UnauthorizedError("Invalid username or password.");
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
