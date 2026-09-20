import { describe, expect, it } from "bun:test";
import { McpAuthError } from "@mcp/auth/gate";
import { SessionStore } from "@mcp/auth/session-store";
import { assembleMcpTools } from "@mcp/tools/query";
import { SERVICE_CATALOG_ENTRIES } from "@mcp/tools/schema/inventory";
import { createSqlTools } from "@mcp/tools/sql";
import { API } from "@ndb/platform";
import { requireNamed } from "@tests/mcp/require-named";

const API_ORIGIN = "http://127.0.0.1:8000";

const stubSql = {
  describeSchema: () => ({ overview: "", tables: [], enums: [] }),
  executeSelect: async () => ({ columns: [], rows: [], rowCount: 0, truncated: false }),
};

function jsonResponse(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  });
}

async function authenticatedSession() {
  const session = new SessionStore({
    apiOrigin: API_ORIGIN,
    fetchImpl: async (url, init) => {
      if (url.endsWith(API.auth.session.login) && init?.method === "POST") {
        return jsonResponse(200, {
          data: { sessionToken: "t", refreshToken: "r", expiresIn: 3600 },
        });
      }
      if (url.endsWith(API.users.me.get)) {
        return jsonResponse(200, {
          data: { id: "u1", username: "usher", role: "user", multifactorEnabled: false },
        });
      }
      throw new Error(`unexpected ${url}`);
    },
  });
  await session.login({ username: "usher", password: "x" });
  return session;
}

const SQL_TOOLS = ["schema_describe", "sql_query"];

describe("assembleMcpTools", () => {
  it("registers full catalog without sql when unauthenticated", () => {
    const session = new SessionStore({ apiOrigin: "http://127.0.0.1:8000" });
    const names = assembleMcpTools({ session, localFiles: true })
      .map((tool) => tool.name)
      .sort();
    const catalogNames = SERVICE_CATALOG_ENTRIES.map((entry) => entry.name).sort();
    const withoutSql = catalogNames.filter((name) => !SQL_TOOLS.includes(name));
    expect(names).toEqual(withoutSql);
    expect(names).toContain("accounts_list");
    expect(names).not.toContain("sql_query");
  });

  it("domain tool without session throws McpAuthError", async () => {
    const session = new SessionStore({ apiOrigin: "http://127.0.0.1:8000" });
    const tools = assembleMcpTools({ session });
    const list = requireNamed(tools, "accounts_list");
    await expect(list.handler({})).rejects.toThrow(McpAuthError);
  });

  it("every tool the catalog marks as session rejects a signed-out caller", async () => {
    const session = new SessionStore({ apiOrigin: "http://127.0.0.1:8000" });
    const tools = assembleMcpTools({ session, sql: stubSql, localFiles: true });
    const gated = SERVICE_CATALOG_ENTRIES.filter((entry) => entry.access === "session");

    expect(gated.length).toBeGreaterThan(60);
    for (const entry of gated) {
      await expect(requireNamed(tools, entry.name).handler({})).rejects.toThrow(McpAuthError);
    }
  });

  it("registers SQL tools only through createSqlTools", () => {
    const session = new SessionStore({ apiOrigin: "http://127.0.0.1:8000" });
    const sqlTools = createSqlTools({ session, sql: stubSql });
    expect(sqlTools.map((tool) => tool.name)).toEqual(SQL_TOOLS);
  });

  it("registers every service catalog tool when authenticated with sql", async () => {
    const session = await authenticatedSession();
    const names = assembleMcpTools({ session, sql: stubSql, localFiles: true })
      .map((tool) => tool.name)
      .sort();
    const catalogNames = SERVICE_CATALOG_ENTRIES.map((entry) => entry.name).sort();
    expect(names).toEqual(catalogNames);
  });

  it("omits tools that touch local files unless enabled", () => {
    const session = new SessionStore({ apiOrigin: "http://127.0.0.1:8000" });
    const names = assembleMcpTools({ session }).map((tool) => tool.name);

    for (const name of [
      "statements_upload",
      "statements_download",
      "backup_import",
      "backup_download",
    ]) {
      expect(names).not.toContain(name);
    }
    expect(names).toContain("statements_sync");
    expect(names).toContain("backup_export");
  });
});
