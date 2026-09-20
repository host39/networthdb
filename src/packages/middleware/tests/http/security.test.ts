import { describe, expect, test } from "bun:test";
import { security } from "@ndb/middleware";
import { Hono } from "hono";

describe("security middleware", () => {
  test("returns 413 PAYLOAD_TOO_LARGE when Content-Length exceeds limit", async () => {
    const app = new Hono();
    app.use("*", security());
    app.post("/api/v1/test", (c) => c.json({ ok: true }));

    const response = await app.request("/api/v1/test", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        "Content-Length": String(128 * 1024),
      },
      body: "{}",
    });

    expect(response.status).toBe(413);
    const body = await response.json();
    expect(body).toEqual({
      error: "Request body is too large.",
      code: "PAYLOAD_TOO_LARGE",
    });
  });

  test("returns 413 for a chunked body with no Content-Length", async () => {
    const app = new Hono();
    app.use("*", security());
    app.post("/api/v1/test", async (c) => c.json({ bytes: (await c.req.text()).length }));

    const chunk = new TextEncoder().encode("x".repeat(32 * 1024));
    const stream = new ReadableStream<Uint8Array>({
      start(controller) {
        for (let index = 0; index < 4; index += 1) {
          controller.enqueue(chunk);
        }
        controller.close();
      },
    });
    const response = await app.request(
      new Request("http://localhost/api/v1/test", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: stream,
        duplex: "half",
      } as RequestInit)
    );

    expect(response.status).toBe(413);
  });

  test("lets a small body through with security headers", async () => {
    const app = new Hono();
    app.use("*", security());
    app.post("/api/v1/test", (c) => c.json({ ok: true }));

    const response = await app.request("/api/v1/test", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: "{}",
    });

    expect(response.status).toBe(200);
    expect(response.headers.get("X-Content-Type-Options")).toBe("nosniff");
  });

  test("allows a large body on the bulk transaction routes only", async () => {
    const app = new Hono();
    app.use("*", security());
    app.post("/api/v1/accounts/a/transactions/bulk", (c) => c.json({ ok: true }));
    app.post("/api/v1/accounts/a/transactions", (c) => c.json({ ok: true }));
    const big = JSON.stringify({ padding: "x".repeat(512 * 1024) });
    const send = (path: string) =>
      app.request(path, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: big,
      });

    expect((await send("/api/v1/accounts/a/transactions/bulk")).status).toBe(200);
    expect((await send("/api/v1/accounts/a/transactions")).status).toBe(413);
  });
});
