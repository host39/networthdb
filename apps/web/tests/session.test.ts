import { afterAll, afterEach, beforeEach, describe, expect, it, rs } from "@rstest/core";
import type { Session } from "@web/session";

const KEY = "networthdb.session";
const stored = new Map<string, string>();
const browser = new EventTarget();
rs.stubGlobal("window", browser);
rs.stubGlobal("localStorage", {
  getItem: (key: string) => stored.get(key) ?? null,
  setItem: (key: string, value: string) => stored.set(key, value),
  removeItem: (key: string) => stored.delete(key),
});

const { me } = await import("@web/api/auth");
const { send } = await import("@web/api/client");
const { getSession, getSessionGeneration, setSession } = await import("@web/session");

const first: Session = {
  token: "first-session",
  user: {
    id: "10000000-0000-4000-8000-000000000001",
    username: "first",
    displayName: "First",
    role: "user",
    disabled: false,
    pending: false,
    createdAt: "2026-01-01T00:00:00Z",
    updatedAt: "2026-01-01T00:00:00Z",
  },
};
const second: Session = {
  token: "second-session",
  user: {
    ...first.user,
    id: "10000000-0000-4000-8000-000000000002",
    username: "second",
    displayName: "Second",
  },
};

beforeEach(() => {
  setSession(first);
});
afterEach(() => {
  setSession(null);
  rs.restoreAllMocks();
});
afterAll(() => {
  rs.unstubAllGlobals();
});

describe("session changes", () => {
  it("invalidates the current read scope on session expiry", async () => {
    const generation = getSessionGeneration();
    rs.spyOn(globalThis, "fetch").mockResolvedValueOnce(
      Response.json({ error: "Unauthorized", code: "UNAUTHORIZED" }, { status: 401 })
    );

    await expect(send("/api/v1/accounts")).rejects.toMatchObject({ status: 401 });
    expect(getSession()).toBeNull();
    expect(getSessionGeneration()).toBe(generation + 1);
    setSession(second);
    expect(getSessionGeneration()).toBe(generation + 2);
  });

  it("invalidates the current read scope on sign-out in another tab", () => {
    const generation = getSessionGeneration();
    stored.delete(KEY);
    browser.dispatchEvent(Object.assign(new Event("storage"), { key: KEY }));

    expect(getSession()).toBeNull();
    expect(getSessionGeneration()).toBe(generation + 1);
    setSession(second);
    expect(getSessionGeneration()).toBe(generation + 2);
  });

  it("keeps loaded data when the same user's profile changes", () => {
    const generation = getSessionGeneration();
    setSession({ ...first, user: { ...first.user, displayName: "Changed" } });

    expect(getSession()?.user.displayName).toBe("Changed");
    expect(getSessionGeneration()).toBe(generation);
  });

  it("ignores a profile response from a session that already ended", async () => {
    rs.spyOn(globalThis, "fetch").mockImplementationOnce(async () => {
      setSession(second);
      return Response.json({ data: { ...first.user, displayName: "Changed" } });
    });

    await me();
    expect(getSession()).toEqual(second);
  });
});
