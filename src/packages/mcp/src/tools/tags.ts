import type { SessionStore } from "@mcp/auth/session-store";
import type { McpToolDefinition } from "@mcp/helpers";
import { appendQuery, bindMethod } from "@mcp/tools/helpers";
import { catalogEntry } from "@mcp/tools/schema/inventory";
import { API, apiPath } from "@ndb/platform";
import { z } from "zod";

const tagsListSchema = z.object({
  q: z.string().optional(),
  limit: z.number().int().positive().optional(),
  offset: z.number().int().nonnegative().optional(),
});

const tagsCreateSchema = z.object({
  name: z.string().min(1),
});

const tagsPatchSchema = z.object({
  id: z.string().uuid(),
  name: z.string().min(1),
});

const tagsDeleteSchema = z.object({
  id: z.string().uuid(),
});

export function createTagTools(session: SessionStore): McpToolDefinition[] {
  return [
    bindMethod({
      session,
      catalog: catalogEntry("tags_list"),
      schema: tagsListSchema,
      invoke: async (input) => {
        const path = appendQuery(API.tags.list, {
          q: input.q,
          limit: input.limit !== undefined ? String(input.limit) : undefined,
          offset: input.offset !== undefined ? String(input.offset) : undefined,
        });
        return session.getJson(path);
      },
    }),
    bindMethod({
      session,
      catalog: catalogEntry("tags_create"),
      schema: tagsCreateSchema,
      invoke: async (input) => {
        return session.requestJson("POST", API.tags.create, input);
      },
    }),
    bindMethod({
      session,
      catalog: catalogEntry("tags_patch"),
      schema: tagsPatchSchema,
      invoke: async (input) => {
        const { id, name } = input;
        return session.requestJson("PATCH", apiPath(API.tags.patch, { tagId: id }), { name });
      },
    }),
    bindMethod({
      session,
      catalog: catalogEntry("tags_delete"),
      schema: tagsDeleteSchema,
      invoke: async (input) => {
        return session.requestJson("DELETE", apiPath(API.tags.delete, { tagId: input.id }));
      },
    }),
  ];
}
