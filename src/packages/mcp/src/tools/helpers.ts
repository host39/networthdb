import { requireSession } from "@mcp/auth/gate";
import type { SessionStore } from "@mcp/auth/session-store";
import type { McpToolDefinition, ToolSchema } from "@mcp/helpers";
import { toMcpJson } from "@mcp/helpers";
import { formatToolDescription } from "@mcp/tools/schema";
import type { ServiceCatalogEntry } from "@mcp/tools/schema/inventory";
import type { z } from "zod";

export function stripUndefined<T extends Record<string, unknown>>(body: T): Partial<T> {
  return Object.fromEntries(
    Object.entries(body).filter(([, value]) => value !== undefined)
  ) as Partial<T>;
}

export function appendQuery(path: string, query: Record<string, unknown>): string {
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(query)) {
    if (value !== undefined && value !== "") {
      params.set(key, String(value));
    }
  }
  const serialized = params.toString();
  return serialized ? `${path}?${serialized}` : path;
}

/**
 * Builds a tool from its catalog entry. The entry's `access` is enforced here, so a tool marked
 * `session` cannot run without a signed-in user even if its handler forgets to check.
 */
export function bindMethod<S extends ToolSchema>(options: {
  session: SessionStore;
  catalog: ServiceCatalogEntry;
  schema: S;
  invoke: (args: z.infer<S>) => Promise<unknown>;
}): McpToolDefinition<S> {
  return {
    name: options.catalog.name,
    description: formatToolDescription(options.catalog),
    schema: options.schema,
    handler: async (args) => {
      if (options.catalog.access === "session") {
        requireSession(options.session);
      }
      return toMcpJson(await options.invoke(args));
    },
  };
}
