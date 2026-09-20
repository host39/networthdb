import { Session } from "@core/domains/auth/entities/session";
import type { AuthContext, SessionTokenPair } from "@core/domains/auth/helpers";
import type { SessionRepository } from "@core/domains/auth/repositories/session-repository";
import type { TokenDigest } from "@core/ports/auth";
import { findFirst } from "@core/shared/query";

const TOKEN_BYTE_LENGTH = 32;
// How long the token just rotated away is still honoured. A reload or a dropped connection can
// lose the reply that carried the new token, and the browser then retries with the old one.
const RETRY_WINDOW_MS = 10_000;

type SessionLifecycleConfig = {
  session: number;
  refresh: number;
  /** Longest a session may live from sign-in, however often it is refreshed. */
  max: number;
};

type SessionRevokeTarget = { sessionId: string } | { userId: string };

export class SessionLifecycle {
  constructor(
    private readonly sessions: SessionRepository,
    private readonly tokens: TokenDigest,
    private readonly ttl: SessionLifecycleConfig
  ) {}

  async issue(userId: string, auth: AuthContext): Promise<SessionTokenPair> {
    const pair = this._createTokenPair();
    const now = new Date();
    const session = new Session(
      crypto.randomUUID(),
      userId,
      this.tokens.sha256Hex(pair.sessionToken),
      this.tokens.sha256Hex(pair.refreshToken),
      new Date(now.getTime() + this.ttl.session),
      this._refreshExpiry(now, now),
      now,
      auth.amr,
      auth.acr
    );
    await this.sessions.create(session);

    return pair;
  }

  /** Null when the refresh token was already spent by another request. */
  async rotate(session: Session, refreshToken: string): Promise<SessionTokenPair | null> {
    const pair = this._createTokenPair();
    const now = new Date();
    const rotated = session.withRotatedTokens({
      sessionHash: this.tokens.sha256Hex(pair.sessionToken),
      refreshHash: this.tokens.sha256Hex(pair.refreshToken),
      sessionExpiresAt: new Date(now.getTime() + this.ttl.session),
      refreshExpiresAt: this._refreshExpiry(now, session.createdAt),
      // A retry with the previous token keeps the original marker, so retrying cannot stretch
      // the window, and the token that got lost stays unusable.
      rotation:
        session.rotation && session.refreshHash !== this.tokens.sha256Hex(refreshToken)
          ? session.rotation
          : { refreshHash: session.refreshHash, at: now },
    });

    return (await this.sessions.rotate(session.refreshHash, rotated)) ? pair : null;
  }

  // A refresh token is single use. One that was rotated away and comes back after the retry
  // window is being replayed: either it was stolen or the newer one was, and the server cannot
  // tell which. The session is ended, so whoever holds the other token is signed out too.
  async findByRefreshToken(refreshToken: string): Promise<Session | null> {
    const hash = this.tokens.sha256Hex(refreshToken);
    const find = this.sessions.findByFilters.bind(this.sessions);
    const session = await findFirst(find, { refreshHash: hash });
    if (session) {
      return session;
    }

    const replayed = await findFirst(find, { previousRefreshHash: hash });
    if (!replayed?.rotation) {
      return null;
    }
    if (Date.now() - replayed.rotation.at.getTime() <= RETRY_WINDOW_MS) {
      return replayed;
    }
    await this.sessions.delete({ id: replayed.id });
    return null;
  }

  async findValidSession(sessionToken: string): Promise<Session | null> {
    const session = await findFirst(this.sessions.findByFilters.bind(this.sessions), {
      sessionHash: this.tokens.sha256Hex(sessionToken),
    });
    if (!session?.isSessionValid()) {
      return null;
    }

    return session;
  }

  async revoke(target: SessionRevokeTarget): Promise<void> {
    if ("sessionId" in target) {
      const session = await this.sessions.findById(target.sessionId);
      if (!session || session.revokedAt !== null) {
        return;
      }

      await this.sessions.save(session.withRevoked(new Date()));
      return;
    }

    await this.sessions.delete({ userId: target.userId });
  }

  // Refreshing slides the expiry forward, but never past the session's absolute lifetime, so a
  // stolen refresh token cannot be kept alive forever.
  private _refreshExpiry(now: Date, createdAt: Date): Date {
    return new Date(Math.min(now.getTime() + this.ttl.refresh, createdAt.getTime() + this.ttl.max));
  }

  private _createTokenPair(): SessionTokenPair {
    return {
      sessionToken: this.tokens.randomHex(TOKEN_BYTE_LENGTH),
      refreshToken: this.tokens.randomHex(TOKEN_BYTE_LENGTH),
      expiresIn: Math.floor(this.ttl.session / 1000),
    };
  }
}
