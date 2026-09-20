import { access, readFile, writeFile } from "node:fs/promises";
import { basename } from "node:path";
import type { SessionStore } from "@mcp/auth/session-store";
import type { McpToolDefinition } from "@mcp/helpers";
import { appendQuery, bindMethod } from "@mcp/tools/helpers";
import { accountIdField } from "@mcp/tools/schema";
import { catalogEntry } from "@mcp/tools/schema/inventory";
import { API, apiPath } from "@ndb/platform";
import { z } from "zod";

const statementsSyncSchema = z.object({
  accountId: accountIdField,
  financialYear: z.string().optional().describe("Optional financial year key for scoped sync."),
  force: z
    .boolean()
    .optional()
    .describe(
      "When true, wipe vault statement artifacts for the account and re-fetch from opening date."
    ),
});

const statementsUploadSchema = z.object({
  path: z.string().min(1),
  accountId: z.string().uuid(),
  format: z.string().min(1),
  statementKind: z.string().optional(),
  coveredMonth: z.string().optional(),
  yearKey: z.string().optional(),
});

const statementsDownloadSchema = z.object({
  id: z.string().uuid(),
  statementDate: z.string().min(1),
  format: z.string().min(1),
  dest_path: z.string().min(1),
});

const statementsMarkSyncedSchema = z.object({
  id: z.string().uuid(),
  period: z.string().min(1),
  transactions_synced: z.boolean(),
  transactions_import_id: z.string().uuid().nullable(),
});

async function assertPathReadable(path: string): Promise<void> {
  try {
    await access(path);
  } catch {
    throw new Error(`mcp.statements.path.not-found ${path}`);
  }
}

export function createStatementTools(session: SessionStore): McpToolDefinition[] {
  return [
    bindMethod({
      session,
      catalog: catalogEntry("statements_sync"),
      schema: statementsSyncSchema,
      invoke: async (input) => {
        return session.requestJson("POST", API.accounts.statements.sync, {
          accountId: input.accountId,
          financialYear: input.financialYear,
          force: input.force,
        });
      },
    }),
    bindMethod({
      session,
      catalog: catalogEntry("statements_upload"),
      schema: statementsUploadSchema,
      invoke: async (input) => {
        await assertPathReadable(input.path);
        const bytes = await readFile(input.path);
        const form = new FormData();
        form.append("accountId", input.accountId);
        form.append("format", input.format);
        form.append("file", new Blob([bytes]), basename(input.path));
        if (input.statementKind !== undefined) {
          form.append("statementKind", input.statementKind);
        }
        if (input.coveredMonth !== undefined) {
          form.append("coveredMonth", input.coveredMonth);
        }
        if (input.yearKey !== undefined) {
          form.append("yearKey", input.yearKey);
        }
        return session.requestForm(API.accounts.files.upload, form);
      },
    }),
    bindMethod({
      session,
      catalog: catalogEntry("statements_download"),
      schema: statementsDownloadSchema,
      invoke: async (input) => {
        const path = appendQuery(apiPath(API.accounts.files.download, { accountId: input.id }), {
          statementDate: input.statementDate,
          format: input.format,
        });
        const { buffer, filename } = await session.requestBytes(path);
        await writeFile(input.dest_path, buffer);
        return {
          path: input.dest_path,
          filename: filename ?? basename(input.dest_path),
          bytes: buffer.byteLength,
        };
      },
    }),
    bindMethod({
      session,
      catalog: catalogEntry("statements_mark_synced"),
      schema: statementsMarkSyncedSchema,
      invoke: async (input) => {
        return session.requestJson(
          "PATCH",
          apiPath(API.accounts.statements.transactionsSync, { accountId: input.id }),
          {
            period: input.period,
            transactionsSynced: input.transactions_synced,
            transactionsImportId: input.transactions_import_id,
          }
        );
      },
    }),
  ];
}
