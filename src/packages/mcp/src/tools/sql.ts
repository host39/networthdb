import { requireSession } from "@mcp/auth/gate";
import type { SessionStore } from "@mcp/auth/session-store";
import type { McpToolDefinition } from "@mcp/helpers";
import { bindMethod } from "@mcp/tools/helpers";
import { emptyArgsSchema } from "@mcp/tools/schema";
import { catalogEntry } from "@mcp/tools/schema/inventory";
import type { ReadonlySqlExecutor } from "@ndb/database/readonly";
import { z } from "zod";

const sqlQuerySchema = z.object({
  sql: z.string().min(1).describe("SQL to run as-is. Add LIMIT yourself for large tables."),
});

export function createSqlTools(options: {
  session: SessionStore;
  sql: ReadonlySqlExecutor;
}): McpToolDefinition[] {
  const { session, sql } = options;

  return [
    bindMethod({
      session,
      catalog: catalogEntry("schema_describe"),
      schema: emptyArgsSchema,
      invoke: async () => {
        return sql.describeSchema();
      },
    }),
    bindMethod({
      session,
      catalog: catalogEntry("sql_query"),
      schema: sqlQuerySchema,
      invoke: async (input) => {
        const user = requireSession(session);
        return sql.executeSelect(input.sql, user.id);
      },
    }),
  ];
}
