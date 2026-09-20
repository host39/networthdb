import type { SessionStore } from "@mcp/auth/session-store";
import type { McpToolDefinition } from "@mcp/helpers";
import { appendQuery, bindMethod } from "@mcp/tools/helpers";
import { emptyArgsSchema } from "@mcp/tools/schema";
import { catalogEntry } from "@mcp/tools/schema/inventory";
import { API, apiPath } from "@ndb/platform";
import { z } from "zod";

const creditCardsCatalogListSchema = z.object({
  tag: z.string().min(1).optional(),
});

const creditCardsCatalogGetSchema = z.object({
  bank: z.string().min(1),
  variant: z.string().min(1),
});

const creditCardsBenefitsGetSchema = z.object({
  slotId: z.string().min(1),
});

export function createCreditCardTools(session: SessionStore): McpToolDefinition[] {
  return [
    bindMethod({
      session,
      catalog: catalogEntry("credit_cards_catalog_list"),
      schema: creditCardsCatalogListSchema,
      invoke: async (input) => {
        const path = appendQuery(API.creditCards.catalog.list, {
          tag: input.tag,
        });
        return session.getJson(path);
      },
    }),
    bindMethod({
      session,
      catalog: catalogEntry("credit_cards_catalog_get"),
      schema: creditCardsCatalogGetSchema,
      invoke: async (input) => {
        const path = apiPath(API.creditCards.catalog.get, {
          bank: input.bank,
          variant: input.variant,
        });
        return session.getJson(path);
      },
    }),
    bindMethod({
      session,
      catalog: catalogEntry("credit_cards_catalog_bulk"),
      schema: emptyArgsSchema,
      invoke: async () => {
        return session.getJson(API.creditCards.catalog.bulk);
      },
    }),
    bindMethod({
      session,
      catalog: catalogEntry("credit_cards_benefits_get"),
      schema: creditCardsBenefitsGetSchema,
      invoke: async (input) => {
        const path = apiPath(API.creditCards.benefits.get, {
          slotId: input.slotId,
        });
        return session.getJson(path);
      },
    }),
  ];
}
