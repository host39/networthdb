import { decodeCeremony, encodeCeremony } from "@core/domains/auth/embedded/webauthn-ceremony";
import { WebAuthnCredential } from "@core/domains/auth/entities/webauthn-credential";
import { WebAuthnSession } from "@core/domains/auth/entities/webauthn-session";
import type { MultifactorProofInput, SessionTokenPair } from "@core/domains/auth/helpers";
import { webauthnAuth } from "@core/domains/auth/helpers";
import type { MultifactorChallengeRepository } from "@core/domains/auth/repositories/multifactor-challenge-repository";
import type { RecoveryCodeRepository } from "@core/domains/auth/repositories/recovery-code-repository";
import type { WebAuthnCredentialRepository } from "@core/domains/auth/repositories/webauthn-credential-repository";
import type { WebAuthnSessionRepository } from "@core/domains/auth/repositories/webauthn-session-repository";
import {
  assertCanEnroll,
  type MultifactorService,
  type ResolvedMultifactorBearer,
} from "@core/domains/auth/services/multifactor-service";
import type { SessionLifecycle } from "@core/domains/auth/services/session-lifecycle";
import type { User } from "@core/domains/user/entities/user/index";
import type { UserRepository } from "@core/domains/user/repositories/user-repository";
import type { VaultSlot } from "@core/domains/user/vault/entities/vault-slot";
import type { VaultService } from "@core/domains/user/vault/services/vault-service";
import type { TokenDigest, WebAuthnRelyingParty } from "@core/ports/auth";
import {
  EntityNotFoundError,
  UnauthorizedError,
  ValidationError,
} from "@core/shared/errors/domain-error";
import { findFirst } from "@core/shared/query";

export type WebAuthnServiceConfig = {
  ttl: {
    session: number;
  };
};

export type WebAuthnBeginResponse = {
  sessionId: string;
  options: Record<string, unknown>;
};

export type WebAuthnCredentialSummary = {
  id: string;
  /** The id the authenticator reports, base64url; what vault passkey slots refer to. */
  credentialId: string;
  name: string;
  createdAt: Date;
};

export class WebAuthnService {
  constructor(
    private readonly users: UserRepository,
    private readonly sessions: SessionLifecycle,
    private readonly challenges: MultifactorChallengeRepository,
    private readonly credentials: WebAuthnCredentialRepository,
    private readonly webauthnSessions: WebAuthnSessionRepository,
    private readonly recoveryCodes: RecoveryCodeRepository,
    private readonly tokens: TokenDigest,
    private readonly webauthn: WebAuthnRelyingParty,
    private readonly config: WebAuthnServiceConfig,
    private readonly multifactor: MultifactorService,
    private readonly vaultService: VaultService
  ) {}

  async registerBegin(
    bearer: ResolvedMultifactorBearer,
    input: MultifactorProofInput
  ): Promise<WebAuthnBeginResponse> {
    assertCanEnroll(bearer);
    this._requireRp();
    await this.multifactor.requireStepUp(bearer, input);

    const user = bearer.user;
    const credentials = await this.credentials.findByFilters(
      { userId: user.id },
      { column: "createdAt", direction: "asc" }
    );
    const options = await this.webauthn.createRegistrationOptions(
      { id: user.id, username: user.username.toString() },
      credentials
    );
    const sessionId = await this._storeCeremony(user.id, "registration", options);

    return { sessionId, options };
  }

  async registerFinish(
    bearer: ResolvedMultifactorBearer,
    sessionId: string,
    response: Record<string, unknown>,
    name?: string
  ): Promise<SessionTokenPair> {
    assertCanEnroll(bearer);
    this._requireRp();
    const user = bearer.user;
    const ceremony = await this._takeCeremony(sessionId, user.id, "registration");
    // The library throws on a malformed or mismatched response; that is a failed proof, not a
    // server fault.
    const verified = await this.webauthn
      .verifyRegistration(ceremony.options, response)
      .catch(() => null);
    if (!verified?.verified) {
      throw new UnauthorizedError("WebAuthn verification failed.");
    }

    const credentialName = name?.trim() || "Passkey";
    const credential = new WebAuthnCredential(
      crypto.randomUUID(),
      user.id,
      verified.credentialId,
      verified.publicKey,
      verified.attestationType,
      verified.transports,
      verified.counter,
      verified.multiDevice,
      verified.backedUp,
      credentialName,
      Buffer.alloc(16),
      new Date()
    );
    await this.credentials.create(credential);
    await this.users.save(user.withMultifactorEnabled(true));

    if (bearer.kind === "challenge") {
      await this.multifactor.claimChallenge(bearer.challengeId);
    }

    await this.sessions.revoke({ userId: user.id });
    return this.sessions.issue(user.id, webauthnAuth());
  }

  async beginReset(user: User): Promise<WebAuthnBeginResponse> {
    this._requireRp();
    const credentials = await this.credentials.findByFilters(
      { userId: user.id },
      { column: "createdAt", direction: "asc" }
    );
    if (credentials.length === 0) {
      throw new ValidationError("No passkeys are enrolled.");
    }

    const options = await this.webauthn.createAuthenticationOptions(
      { username: user.username.toString() },
      credentials
    );
    const sessionId = await this._storeCeremony(user.id, "authentication", options);
    return { sessionId, options };
  }

  async beginAdvanced(user: User, vaultSlots: VaultSlot[]): Promise<WebAuthnBeginResponse> {
    this._requireRp();
    const credentials = await this.credentials.findByFilters(
      { userId: user.id },
      { column: "createdAt", direction: "asc" }
    );
    const prfCredentials = this.vaultService.filterPrf(vaultSlots, credentials);

    if (prfCredentials.length === 0) {
      throw new ValidationError("No passkey supports vault recovery.");
    }

    const options = await this.webauthn.createAuthenticationOptions(
      { username: user.username.toString() },
      prfCredentials
    );
    const sessionId = await this._storeCeremony(user.id, "authentication", options);
    return { sessionId, options };
  }

  // Starting a passkey check needs no proof: the signed answer to this challenge is the proof,
  // and it is verified (and counted toward lockout) when it comes back.
  async loginBegin(bearer: ResolvedMultifactorBearer): Promise<WebAuthnBeginResponse> {
    this._requireRp();
    const user = bearer.user;
    const credentials = await this.credentials.findByFilters(
      { userId: user.id },
      { column: "createdAt", direction: "asc" }
    );
    if (credentials.length === 0) {
      throw new ValidationError("No passkeys are enrolled.");
    }

    const options = await this.webauthn.createAuthenticationOptions(
      { username: user.username.toString() },
      credentials
    );
    const sessionId = await this._storeCeremony(user.id, "authentication", options);
    return { sessionId, options };
  }

  async loginFinish(
    multifactorToken: string,
    sessionId: string,
    response: Record<string, unknown>
  ): Promise<SessionTokenPair> {
    this._requireRp();
    const challenge = await findFirst(this.challenges.findByFilters.bind(this.challenges), {
      tokenHash: this.tokens.sha256Hex(multifactorToken),
    });
    if (!challenge?.isValid()) {
      throw new UnauthorizedError("Session is invalid or expired.");
    }

    const user = await this.users.findById(challenge.userId);
    if (!user || user.totp.isLocked()) {
      throw new UnauthorizedError("Invalid username or password.");
    }

    try {
      await this.verifyReturningCredential(user, sessionId, response);
    } catch (error) {
      if (error instanceof UnauthorizedError) {
        await this.multifactor.recordFailure(user);
      }
      throw error;
    }

    await this.multifactor.claimChallenge(challenge.id);
    await this.multifactor.clearFailures(user.id);
    await this.sessions.revoke({ userId: user.id });
    return this.sessions.issue(user.id, webauthnAuth());
  }

  /** Checks a passkey assertion for `user` and returns the id of the passkey that signed it. */
  async verifyReturningCredential(
    user: User,
    sessionId: string,
    response: Record<string, unknown>
  ): Promise<Buffer> {
    this._requireRp();
    const ceremony = await this._takeCeremony(sessionId, user.id, "authentication");
    const responseId = typeof response.id === "string" ? response.id : "";
    const credential = await findFirst(this.credentials.findByFilters.bind(this.credentials), {
      userId: user.id,
      credentialId: Buffer.from(responseId, "base64url"),
    });
    if (!credential) {
      throw new UnauthorizedError("Invalid username or password.");
    }

    // The library throws on a malformed or mismatched response; that is a failed proof, not a
    // server fault.
    const verified = await this.webauthn
      .verifyAuthentication(ceremony.options, response, credential)
      .catch(() => null);
    if (!verified?.verified) {
      throw new UnauthorizedError("Invalid username or password.");
    }

    await this.credentials.save(
      credential.withAuthenticatorState(verified.newCounter, verified.credentialBackedUp)
    );
    return credential.credentialId;
  }

  async list(user: User): Promise<{ items: WebAuthnCredentialSummary[]; total: number }> {
    const credentials = await this.credentials.findByFilters(
      { userId: user.id },
      { column: "createdAt", direction: "asc" }
    );
    const items = credentials.map((credential) => ({
      id: credential.id,
      credentialId: credential.credentialId.toString("base64url"),
      name: credential.name,
      createdAt: credential.createdAt,
    }));

    return { items, total: items.length };
  }

  async delete(user: User, credentialId: string, proof: MultifactorProofInput): Promise<void> {
    const stored = await this._get(user.id);
    await this.multifactor.verifyProof(stored, proof);

    const credential = await this.credentials.findById(credentialId);
    if (!credential || credential.userId !== stored.id) {
      throw new EntityNotFoundError("WebAuthnCredential", credentialId);
    }

    const count = await this.credentials.aggregate({ userId: stored.id });
    const hasTotp = stored.totp.hasTotp();
    const roleRequired = this.multifactor.requiresEnrollment(stored.role);
    if (count <= 1 && !hasTotp && roleRequired) {
      throw new ValidationError("Cannot disable the last authentication method.");
    }

    const hasVaultSlot = await this.vaultService.canDeleteCredential(
      stored.id,
      credential.credentialId
    );

    await this.credentials.delete({ id: credential.id });
    if (hasVaultSlot) {
      await this.vaultService.deleteCredential(stored.id, credential.credentialId);
    }
    const newCount = count - 1;
    const enabled = hasTotp || newCount > 0;
    await this.users.save(stored.withMultifactorEnabled(enabled));
    if (!hasTotp && newCount === 0) {
      await this.recoveryCodes.delete({ userId: stored.id });
    }
    await this.sessions.revoke({ userId: stored.id });
  }

  private async _storeCeremony(
    userId: string,
    kind: "registration" | "authentication",
    options: Record<string, unknown>
  ): Promise<string> {
    const now = new Date();
    const session = new WebAuthnSession(
      crypto.randomUUID(),
      userId,
      encodeCeremony({ kind, options }),
      new Date(now.getTime() + this.config.ttl.session),
      now
    );
    await this.webauthnSessions.create(session);
    return session.id;
  }

  // Taking the row spends the challenge whether or not the proof then verifies: a challenge
  // must never be answered twice.
  private async _takeCeremony(
    sessionId: string,
    userId: string,
    expectedKind: "registration" | "authentication"
  ) {
    const session = await this.webauthnSessions.take(sessionId);
    if (!session?.isValid() || session.userId !== userId) {
      throw new ValidationError("WebAuthn session is invalid.");
    }

    const ceremony = decodeCeremony(session.sessionData);
    if (ceremony.kind !== expectedKind) {
      throw new ValidationError("WebAuthn session is invalid.");
    }

    return ceremony;
  }

  private _requireRp(): void {
    if (!this.webauthn.isConfigured()) {
      throw new ValidationError("Passkeys are not configured.");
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
