import { describe, expect, test } from "bun:test";
import { SessionStore } from "@mcp/auth/session-store";
import { createStatementTools } from "@mcp/tools/statements";
import { API, apiPath } from "@ndb/platform";
import { requireNamed } from "@tests/mcp/require-named";

const API_ORIGIN = "http://127.0.0.1:8000";
const ACCOUNT_ID = "00000000-0000-4000-8000-0000000000aa";
const IMPORT_ID = "00000000-0000-4000-8000-0000000000bb";

function jsonResponse(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  });
}

describe("createStatementTools", () => {
  test("statements_mark_synced sends PATCH with the API field names", async () => {
    const syncPath = apiPath(API.accounts.statements.transactionsSync, { accountId: ACCOUNT_ID });
    let sent: { method?: string; body?: unknown } = {};

    const store = new SessionStore({
      apiOrigin: API_ORIGIN,
      fetchImpl: async (url, init) => {
        if (url.endsWith(API.auth.session.login)) {
          return jsonResponse(200, {
            data: { sessionToken: "session-abc", refreshToken: "refresh-xyz", expiresIn: 3600 },
          });
        }
        if (url.endsWith(API.users.me.get)) {
          return jsonResponse(200, {
            data: { id: "user-1", username: "usher", role: "user", multifactorEnabled: false },
          });
        }
        if (url.endsWith(syncPath)) {
          sent = { method: init?.method, body: JSON.parse(String(init?.body)) };
          return new Response(null, { status: 204 });
        }
        throw new Error(`unexpected fetch ${url}`);
      },
    });
    await store.login({ username: "usher", password: "admin" });

    const tool = requireNamed(createStatementTools(store), "statements_mark_synced");
    await tool.handler({
      id: ACCOUNT_ID,
      period: "2024-06",
      transactions_synced: true,
      transactions_import_id: IMPORT_ID,
    });

    expect(sent.method).toBe("PATCH");
    expect(sent.body).toEqual({
      period: "2024-06",
      transactionsSynced: true,
      transactionsImportId: IMPORT_ID,
    });
  });
});
