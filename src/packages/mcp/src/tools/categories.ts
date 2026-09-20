import type { SessionStore } from "@mcp/auth/session-store";
import type { McpToolDefinition } from "@mcp/helpers";
import { appendQuery, bindMethod } from "@mcp/tools/helpers";
import { catalogEntry } from "@mcp/tools/schema/inventory";
import { API, apiPath } from "@ndb/platform";
import { z } from "zod";

const categoriesListSchema = z.object({
  q: z.string().optional(),
  parentId: z.string().uuid().optional(),
  limit: z.number().int().positive().optional(),
  offset: z.number().int().nonnegative().optional(),
});

const categoriesCreateSchema = z.object({
  name: z.string().min(1),
  parentId: z.string().uuid().nullable(),
});

const categoriesPatchSchema = z.object({
  id: z.string().uuid(),
  name: z.string().min(1),
});

const categoriesDeleteSchema = z.object({
  id: z.string().uuid(),
});

export function createCategoryTools(session: SessionStore): McpToolDefinition[] {
  return [
    bindMethod({
      session,
      catalog: catalogEntry("categories_list"),
      schema: categoriesListSchema,
      invoke: async (input) => {
        const path = appendQuery(API.categories.list, {
          q: input.q,
          parentId: input.parentId,
          limit: input.limit !== undefined ? String(input.limit) : undefined,
          offset: input.offset !== undefined ? String(input.offset) : undefined,
        });
        return session.getJson(path);
      },
    }),
    bindMethod({
      session,
      catalog: catalogEntry("categories_create"),
      schema: categoriesCreateSchema,
      invoke: async (input) => {
        return session.requestJson("POST", API.categories.create, input);
      },
    }),
    bindMethod({
      session,
      catalog: catalogEntry("categories_patch"),
      schema: categoriesPatchSchema,
      invoke: async (input) => {
        const { id, name } = input;
        return session.requestJson("PATCH", apiPath(API.categories.patch, { categoryId: id }), {
          name,
        });
      },
    }),
    bindMethod({
      session,
      catalog: catalogEntry("categories_delete"),
      schema: categoriesDeleteSchema,
      invoke: async (input) => {
        return session.requestJson(
          "DELETE",
          apiPath(API.categories.delete, { categoryId: input.id })
        );
      },
    }),
  ];
}
