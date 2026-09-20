import type { SessionStore } from "@mcp/auth/session-store";
import type { McpToolDefinition } from "@mcp/helpers";
import { appendQuery, bindMethod, stripUndefined } from "@mcp/tools/helpers";
import { applyRulesBodySchema, ruleGroupIdField } from "@mcp/tools/schema";
import { catalogEntry } from "@mcp/tools/schema/inventory";
import { API, apiPath } from "@ndb/platform";
import { z } from "zod";

const ruleGroupsListSchema = z.object({
  limit: z.number().int().positive().optional(),
  offset: z.number().int().nonnegative().optional(),
});

const ruleGroupsCreateSchema = z.object({
  title: z.string().min(1),
  description: z.string().nullable().optional(),
  sortOrder: z.number().int().optional(),
  active: z.boolean().optional(),
});

const ruleGroupsPatchSchema = z.object({
  id: ruleGroupIdField,
  title: z.string().min(1).optional(),
  description: z.string().nullable().optional(),
  sortOrder: z.number().int().optional(),
  active: z.boolean().optional(),
});

const ruleGroupsIdSchema = z.object({
  id: ruleGroupIdField,
});

const ruleGroupsApplySchema = ruleGroupsIdSchema.extend(applyRulesBodySchema.shape);

export function createRuleGroupTools(session: SessionStore): McpToolDefinition[] {
  return [
    bindMethod({
      session,
      catalog: catalogEntry("rule_groups_list"),
      schema: ruleGroupsListSchema,
      invoke: async (input) => {
        const path = appendQuery(API.ruleGroups.list, {
          limit: input.limit !== undefined ? String(input.limit) : undefined,
          offset: input.offset !== undefined ? String(input.offset) : undefined,
        });
        return session.getJson(path);
      },
    }),
    bindMethod({
      session,
      catalog: catalogEntry("rule_groups_get"),
      schema: ruleGroupsIdSchema,
      invoke: async (input) => {
        return session.getJson(apiPath(API.ruleGroups.get, { ruleGroupId: input.id }));
      },
    }),
    bindMethod({
      session,
      catalog: catalogEntry("rule_groups_create"),
      schema: ruleGroupsCreateSchema,
      invoke: async (input) => {
        return session.requestJson("POST", API.ruleGroups.create, stripUndefined({ ...input }));
      },
    }),
    bindMethod({
      session,
      catalog: catalogEntry("rule_groups_patch"),
      schema: ruleGroupsPatchSchema,
      invoke: async (input) => {
        const { id, ...fields } = input;
        return session.requestJson(
          "PATCH",
          apiPath(API.ruleGroups.patch, { ruleGroupId: id }),
          stripUndefined(fields)
        );
      },
    }),
    bindMethod({
      session,
      catalog: catalogEntry("rule_groups_delete"),
      schema: ruleGroupsIdSchema,
      invoke: async (input) => {
        return session.requestJson(
          "DELETE",
          apiPath(API.ruleGroups.delete, { ruleGroupId: input.id })
        );
      },
    }),
    bindMethod({
      session,
      catalog: catalogEntry("rule_groups_apply"),
      schema: ruleGroupsApplySchema,
      invoke: async (input) => {
        const { id, ...body } = input;
        return session.requestJson(
          "POST",
          apiPath(API.ruleGroups.apply, { ruleGroupId: id }),
          stripUndefined(body)
        );
      },
    }),
  ];
}
