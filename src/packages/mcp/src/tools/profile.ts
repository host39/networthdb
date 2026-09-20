import type { SessionStore } from "@mcp/auth/session-store";
import type { McpToolDefinition } from "@mcp/helpers";
import { assertDisplayNameWritable } from "@mcp/tools/e2ee";
import { bindMethod, stripUndefined } from "@mcp/tools/helpers";
import { emptyArgsSchema } from "@mcp/tools/schema";
import { catalogEntry } from "@mcp/tools/schema/inventory";
import { API } from "@ndb/platform";
import { z } from "zod";

const profilePatchSchema = z
  .object({
    username: z.string().optional(),
    currentPassword: z.string().min(1).optional(),
    newPassword: z.string().min(1).optional(),
    displayName: z.string().optional(),
    clientSettings: z.record(z.string(), z.unknown()).nullable().optional(),
    recoveryEmail: z.union([z.string().trim().min(1), z.null()]).optional(),
  })
  .refine(
    (body) =>
      body.username !== undefined ||
      body.newPassword !== undefined ||
      body.displayName !== undefined ||
      body.clientSettings !== undefined ||
      body.recoveryEmail !== undefined,
    { message: "mcp.profile.patch.no-fields" }
  );

export function createProfileTools(session: SessionStore): McpToolDefinition[] {
  return [
    bindMethod({
      session,
      catalog: catalogEntry("profile_get"),
      schema: emptyArgsSchema,
      invoke: async () => {
        return session.getJson(API.users.me.get);
      },
    }),
    bindMethod({
      session,
      catalog: catalogEntry("profile_patch"),
      schema: profilePatchSchema,
      invoke: async (input) => {
        if (input.displayName !== undefined) {
          await assertDisplayNameWritable(session, input.displayName);
        }
        return session.requestJson("PATCH", API.users.me.patch, stripUndefined({ ...input }));
      },
    }),
  ];
}
