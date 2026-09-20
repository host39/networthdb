import { describe, expect, test } from "bun:test";
import { rateLimit } from "@middleware/auth/ratelimit";
import { Hono } from "hono";

async function seenKey(proxyHops: number, forwardedFor?: string): Promise<string | undefined> {
  let key: string | undefined;
  const auth = {
    allowRequest: async (value: string) => {
      key = value;
      return true;
    },
  };
  const app = new Hono();
  app.use("*", rateLimit(auth, proxyHops));
  app.get("/", (c) => c.text("ok"));

  await app.request("/", { headers: forwardedFor ? { "X-Forwarded-For": forwardedFor } : {} });
  return key;
}

describe("rateLimit", () => {
  test("ignores X-Forwarded-For when no proxy is trusted", async () => {
    expect(await seenKey(0, "203.0.113.9")).toBe("unknown");
  });

  test("uses the entry appended by the trusted proxy", async () => {
    expect(await seenKey(1, "203.0.113.9")).toBe("203.0.113.9");
  });

  test("ignores client-supplied entries left of the trusted hops", async () => {
    expect(await seenKey(1, "10.0.0.1, 203.0.113.9")).toBe("203.0.113.9");
    expect(await seenKey(2, "10.0.0.1, 203.0.113.9, 172.16.0.2")).toBe("203.0.113.9");
  });

  test("falls back to the peer when the header is missing", async () => {
    expect(await seenKey(1)).toBe("unknown");
  });

  test("rejects when the limiter denies the request", async () => {
    const app = new Hono();
    app.use("*", rateLimit({ allowRequest: async () => false }, 0));
    app.get("/", (c) => c.text("ok"));
    app.onError((error, c) => c.text(error.name, 429));

    expect((await app.request("/")).status).toBe(429);
  });
});
