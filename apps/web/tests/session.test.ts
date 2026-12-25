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
const { queryClient } = await import("@web/api/queries");
const { getSession, setSession } = await import("@web/session");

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

function loadedBooks(): void {
  queryClient.setQueryData(["accounts"], [{ name: "First account" }]);
  queryClient.setQueryData(["settings"], { accent: "teal" });
}

function expectEmpty(): void {
  expect(queryClient.getQueryData(["accounts"])).toBeUndefined();
  expect(queryClient.getQueryData(["settings"])).toBeUndefined();
}

beforeEach(() => {
  setSession(first);
  loadedBooks();
});
afterEach(() => {
  setSession(null);
  rs.restoreAllMocks();
});
afterAll(() => {
  rs.unstubAllGlobals();
});

describe("session changes", () => {
  it("clears the first user's books on session expiry", async () => {
    rs.spyOn(globalThis, "fetch").mockResolvedValueOnce(
      Response.json({ error: "Unauthorized", code: "UNAUTHORIZED" }, { status: 401 })
    );

    await expect(send("/api/v1/accounts")).rejects.toMatchObject({ status: 401 });
    expect(getSession()).toBeNull();
    expectEmpty();
    setSession(second);
    expectEmpty();
  });

  it("clears the first user's books on sign-out in another tab", () => {
    stored.delete(KEY);
    browser.dispatchEvent(Object.assign(new Event("storage"), { key: KEY }));

    expect(getSession()).toBeNull();
    expectEmpty();
    setSession(second);
    expectEmpty();
  });

  it("keeps loaded data when the same user's profile changes", () => {
    setSession({ ...first, user: { ...first.user, displayName: "Changed" } });

    expect(getSession()?.user.displayName).toBe("Changed");
    expect(queryClient.getQueryData(["accounts"])).toBeDefined();
    expect(queryClient.getQueryData(["settings"])).toBeDefined();
  });

  it("ignores a profile response from a session that already ended", async () => {
    rs.spyOn(globalThis, "fetch").mockImplementationOnce(async () => {
      setSession(second);
      return Response.json({ data: { ...first.user, displayName: "Changed" } });
    });

    await me();
    expect(getSession()).toEqual(second);
    expectEmpty();
  });
});
