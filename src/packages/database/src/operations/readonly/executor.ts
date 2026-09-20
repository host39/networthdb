import { describeDatabaseSchema } from "@database/operations/describe/describe";
import { guardReadonlySql } from "@database/operations/readonly/guard";
import type { ReadonlySqlExecutor, ReadonlySqlResult } from "@database/operations/readonly/types";
import type { Pool, PoolClient, QueryResult } from "pg";

export type {
  DatabaseSchemaDescription,
  ReadonlySqlExecutor,
  ReadonlySqlResult,
} from "@database/operations/readonly/types";
export { describeDatabaseSchema };

const MAX_ROWS = 500;

const UUID_PATTERN = /^[0-9a-f]{8}-[0-9a-f]{4}-[1-5][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i;

function assertUserId(userId: string): void {
  if (!UUID_PATTERN.test(userId)) {
    throw new Error("database.readonly.invalid-user-id");
  }
}

// A cursor stops the server after MAX_ROWS + 1 rows instead of buffering the full result here.
async function fetchRows(client: PoolClient, sql: string): Promise<QueryResult> {
  if (/^EXPLAIN\b/i.test(sql)) {
    return client.query(sql);
  }

  await client.query(`DECLARE ndb_rows NO SCROLL CURSOR FOR ${sql}`);
  return client.query(`FETCH ${MAX_ROWS + 1} FROM ndb_rows`);
}

export function createReadonlySqlExecutor(pool: Pool): ReadonlySqlExecutor {
  return {
    describeSchema() {
      return describeDatabaseSchema();
    },

    async executeSelect(sql: string, userId: string): Promise<ReadonlySqlResult> {
      assertUserId(userId);
      const guardedSql = guardReadonlySql(sql);
      const client = await pool.connect();

      try {
        // Read-write only long enough to record the tenant; caller SQL runs after the switch.
        await client.query("BEGIN READ WRITE");
        await client.query("SELECT ndb_set_tenant($1)", [userId]);
        await client.query("SET TRANSACTION READ ONLY");
        await client.query(`SET LOCAL statement_timeout = '15s'`);
        const result = await fetchRows(client, guardedSql);

        const rows = result.rows.map((row) => Object.values(row));
        const truncated = rows.length > MAX_ROWS;
        const limitedRows = truncated ? rows.slice(0, MAX_ROWS) : rows;

        return {
          columns: result.fields.map((field) => field.name),
          rows: limitedRows,
          rowCount: limitedRows.length,
          truncated,
        };
      } finally {
        try {
          await client.query("ROLLBACK");
        } catch {
          // Connection may already be aborted.
        }
        client.release();
      }
    },
  };
}
