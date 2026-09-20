import { access, readFile, writeFile } from "node:fs/promises";
import { basename } from "node:path";
import type { SessionStore } from "@mcp/auth/session-store";
import type { McpToolDefinition } from "@mcp/helpers";
import { bindMethod } from "@mcp/tools/helpers";
import { emptyArgsSchema } from "@mcp/tools/schema";
import { catalogEntry } from "@mcp/tools/schema/inventory";
import { API, apiPath } from "@ndb/platform";
import { z } from "zod";

const backupExportSchema = z.object({
  password: z.string().min(12),
});

const backupImportSchema = z.object({
  path: z.string().min(1),
  password: z.string().min(12),
  login_password: z
    .string()
    .min(1)
    .describe("The account's login password; a restore replaces its decryption keys."),
});

const backupDownloadSchema = z.object({
  dest_path: z.string().min(1),
});

async function assertPathReadable(path: string): Promise<void> {
  try {
    await access(path);
  } catch {
    throw new Error(`mcp.backup.path.not-found ${path}`);
  }
}

export function createBackupTools(session: SessionStore): McpToolDefinition[] {
  return [
    bindMethod({
      session,
      catalog: catalogEntry("backup_export"),
      schema: backupExportSchema,
      invoke: async (input) => {
        return session.requestJson("POST", API.backup.export, { password: input.password });
      },
    }),
    bindMethod({
      session,
      catalog: catalogEntry("backup_import"),
      schema: backupImportSchema,
      invoke: async (input) => {
        await assertPathReadable(input.path);
        const bytes = await readFile(input.path);
        const form = new FormData();
        form.append("file", new Blob([new Uint8Array(bytes)]), basename(input.path));
        form.append("password", input.password);
        form.append("loginPassword", input.login_password);
        return session.requestForm(API.backup.import, form);
      },
    }),
    bindMethod({
      session,
      catalog: catalogEntry("backup_download"),
      schema: backupDownloadSchema,
      invoke: async (input) => {
        const { buffer, filename } = await session.requestBytes(apiPath(API.backup.file));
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
      catalog: catalogEntry("backup_status"),
      schema: emptyArgsSchema,
      invoke: async () => {
        return session.requestJson("GET", API.backup.get);
      },
    }),
  ];
}
