import { describe, expect, test } from "bun:test";
import { Session } from "@core/domains/auth/entities/session";
import { passwordOnlyAuth } from "@core/domains/auth/helpers";
import { SessionLifecycle } from "@core/domains/auth/services/session-lifecycle";
import type { TokenDigest } from "@core/ports/auth";
import { InMemorySessionRepository } from "@core/tests/fakes/in-memory-session-repository";

const SESSION_TTL = 15 * 60 * 1000;
const REFRESH_TTL = 24 * 60 * 60 * 1000;
const MAX_TTL = 36 * 60 * 60 * 1000;
const TOLERANCE = 5_000;

const tokens: TokenDigest = {
  randomHex: () => crypto.randomUUID(),
  randomBase64Url: () => crypto.randomUUID(),
  sha256Hex: (value) => `hash:${value}`,
};

function setup() {
  const sessions = new InMemorySessionRepository();
  const lifecycle = new SessionLifecycle(sessions, tokens, {
    session: SESSION_TTL,
    refresh: REFRESH_TTL,
    max: MAX_TTL,
  });
  return { sessions, lifecycle };
}

function expectNear(actual: Date, expected: number): void {
  expect(Math.abs(actual.getTime() - expected)).toBeLessThan(TOLERANCE);
}

describe("SessionLifecycle", () => {
  test("issue expires tokens after the configured millisecond ttl", async () => {
    const { lifecycle } = setup();

    const pair = await lifecycle.issue("user-1", passwordOnlyAuth());
    const session = await lifecycle.findValidSession(pair.sessionToken);

    expect(pair.expiresIn).toBe(SESSION_TTL / 1000);
    expectNear(session?.sessionExpiresAt ?? new Date(0), Date.now() + SESSION_TTL);
    expectNear(session?.refreshExpiresAt ?? new Date(0), Date.now() + REFRESH_TTL);
  });

  test("rotate keeps the configured millisecond ttl", async () => {
    const { lifecycle } = setup();
    const issued = await lifecycle.issue("user-1", passwordOnlyAuth());
    const session = await lifecycle.findValidSession(issued.sessionToken);
    if (!session) {
      throw new Error("missing session");
    }

    const rotated = await lifecycle.rotate(session, issued.refreshToken);
    const current = await lifecycle.findValidSession(rotated?.sessionToken ?? "");

    expectNear(current?.sessionExpiresAt ?? new Date(0), Date.now() + SESSION_TTL);
    expectNear(current?.refreshExpiresAt ?? new Date(0), Date.now() + REFRESH_TTL);
  });

  test("a refresh token is spent by the first rotation that uses it", async () => {
    const { lifecycle } = setup();
    const issued = await lifecycle.issue("user-1", passwordOnlyAuth());
    const session = await lifecycle.findByRefreshToken(issued.refreshToken);
    if (!session) {
      throw new Error("missing session");
    }

    const results = await Promise.all([
      lifecycle.rotate(session, issued.refreshToken),
      lifecycle.rotate(session, issued.refreshToken),
    ]);

    expect(results.filter((pair) => pair !== null)).toHaveLength(1);
  });

  test("refreshing never extends a session past its absolute lifetime", async () => {
    const { sessions, lifecycle } = setup();
    const issued = await lifecycle.issue("user-1", passwordOnlyAuth());
    const session = await lifecycle.findByRefreshToken(issued.refreshToken);
    if (!session) {
      throw new Error("missing session");
    }
    const signedIn = new Date(Date.now() - (MAX_TTL - 60_000));
    const aged = new Session(
      session.id,
      session.userId,
      session.sessionHash,
      session.refreshHash,
      session.sessionExpiresAt,
      session.refreshExpiresAt,
      signedIn,
      session.authAmr,
      session.authAcr
    );
    await sessions.save(aged);

    const rotated = await lifecycle.rotate(aged, issued.refreshToken);
    const current = await lifecycle.findValidSession(rotated?.sessionToken ?? "");

    expectNear(current?.refreshExpiresAt ?? new Date(0), signedIn.getTime() + MAX_TTL);
  });

  async function rotateOnce() {
    const { sessions, lifecycle } = setup();
    const issued = await lifecycle.issue("user-1", passwordOnlyAuth());
    const session = await lifecycle.findByRefreshToken(issued.refreshToken);
    const rotated = session ? await lifecycle.rotate(session, issued.refreshToken) : null;
    const current = (await sessions.findByFilters({ userId: "user-1" }))[0];
    if (!rotated || !current) {
      throw new Error("rotation failed");
    }
    return { sessions, lifecycle, issued, rotated, current };
  }

  test("replaying a rotated refresh token ends the session for every holder", async () => {
    const { sessions, lifecycle, issued, rotated, current } = await rotateOnce();
    await sessions.save(
      current.withRotatedTokens({
        sessionHash: current.sessionHash,
        refreshHash: current.refreshHash,
        sessionExpiresAt: current.sessionExpiresAt,
        refreshExpiresAt: current.refreshExpiresAt,
        rotation: { refreshHash: `hash:${issued.refreshToken}`, at: new Date(Date.now() - 60_000) },
      })
    );

    expect(await lifecycle.findByRefreshToken(issued.refreshToken)).toBeNull();

    expect(await lifecycle.findByRefreshToken(rotated.refreshToken)).toBeNull();
    expect(await lifecycle.findValidSession(rotated.sessionToken)).toBeNull();
  });

  test("a retry right after rotation gets new tokens and the lost ones stay dead", async () => {
    const { lifecycle, issued, rotated } = await rotateOnce();

    const session = await lifecycle.findByRefreshToken(issued.refreshToken);
    const retried = session ? await lifecycle.rotate(session, issued.refreshToken) : null;

    expect(retried).not.toBeNull();
    expect(await lifecycle.findValidSession(retried?.sessionToken ?? "")).not.toBeNull();
    expect(await lifecycle.findValidSession(rotated.sessionToken)).toBeNull();
    expect(await lifecycle.findByRefreshToken(rotated.refreshToken)).toBeNull();
    expect(await lifecycle.findValidSession(retried?.sessionToken ?? "")).not.toBeNull();
  });

  test("an unknown refresh token ends nobody's session", async () => {
    const { lifecycle } = setup();
    const issued = await lifecycle.issue("user-1", passwordOnlyAuth());

    expect(await lifecycle.findByRefreshToken("never-issued")).toBeNull();
    expect(await lifecycle.findValidSession(issued.sessionToken)).not.toBeNull();
  });
});
