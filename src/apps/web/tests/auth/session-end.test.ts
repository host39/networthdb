import { afterEach, describe, expect, mock, test } from "bun:test";
import { resetSessionStorage } from "@tests/web/setup";
import { readRefreshToken, writeRefreshToken } from "@web/contexts/Auth/storage";
import {
  endSession,
  getSessionToken,
  refreshSessionToken,
  resetAuthSessionState,
  watchSession,
} from "@web/utils/api/routes/auth";
import { ApiError } from "@web/utils/api/types";

const realFetch = globalThis.fetch;

function respond(status: number, body: unknown) {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  });
}

const rotated = {
  data: { sessionToken: "new-session", refreshToken: "new-refresh", expiresIn: 900 },
};

afterEach(() => {
  globalThis.fetch = realFetch;
  resetAuthSessionState();
  resetSessionStorage();
});

describe("ending a session", () => {
  test("a refresh that finishes after sign-out does not put the tokens back", async () => {
    writeRefreshToken("old-refresh");
    let finish: (response: Response) => void = () => {};
    globalThis.fetch = mock(
      () => new Promise<Response>((resolve) => (finish = resolve))
    ) as unknown as typeof fetch;

    const refreshing = refreshSessionToken();
    await new Promise((resolve) => setTimeout(resolve, 5));
    endSession();
    finish(respond(200, rotated));
    await refreshing;

    expect(readRefreshToken()).toBeNull();
    await expect(getSessionToken()).rejects.toBeInstanceOf(ApiError);
  });

  test("a rejected refresh reports the lost session once", async () => {
    writeRefreshToken("revoked-refresh");
    globalThis.fetch = mock(async () =>
      respond(401, { error: "Unauthorized", code: "UNAUTHORIZED" })
    ) as unknown as typeof fetch;
    const lost = mock(() => {});
    watchSession(lost);

    await expect(Promise.all([getSessionToken(), getSessionToken()])).rejects.toBeInstanceOf(
      ApiError
    );

    expect(lost).toHaveBeenCalledTimes(1);
  });

  test("a server outage is not treated as a lost session", async () => {
    writeRefreshToken("good-refresh");
    globalThis.fetch = mock(async () =>
      respond(503, { error: "Unavailable", code: "INTERNAL" })
    ) as unknown as typeof fetch;
    const lost = mock(() => {});
    watchSession(lost);

    await expect(getSessionToken()).rejects.toBeInstanceOf(ApiError);

    expect(lost).not.toHaveBeenCalled();
    expect(readRefreshToken()).toBe("good-refresh");
  });
});
