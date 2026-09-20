import type { FetchImpl } from "@mcp/api/client";
import { McpApiError } from "@mcp/api/errors";
import { assembleMcpCatalog } from "@mcp/assemble";
import { McpAuthError } from "@mcp/auth/gate";
import { SessionStore } from "@mcp/auth/session-store";
import { createMcpServer } from "@mcp/server";
import { createMcpHandler } from "@modelcontextprotocol/server";
import type { ReadonlySqlExecutor } from "@ndb/database/readonly";

const WWW_AUTHENTICATE = 'Bearer realm="networthdb"';

type CreateMcpHttpHandlerOptions = {
  apiOrigin: string;
  sql?: ReadonlySqlExecutor;
  fetchImpl?: FetchImpl;
  /** Browser origins allowed to call the server. Non-browser clients send no Origin. */
  allowedOrigins?: string[];
};

function unauthorizedResponse(): Response {
  return new Response(JSON.stringify({ error: "unauthorized" }), {
    status: 401,
    headers: {
      "Content-Type": "application/json",
      "WWW-Authenticate": WWW_AUTHENTICATE,
    },
  });
}

// A page on another site can reach a server bound to localhost (DNS rebinding), so a browser
// request is served only from an origin that was explicitly allowed.
function originNotAllowedResponse(): Response {
  return new Response(JSON.stringify({ error: "origin_not_allowed" }), {
    status: 403,
    headers: { "Content-Type": "application/json" },
  });
}

function corsPreflightResponse(origin: string): Response {
  return new Response(null, {
    status: 204,
    headers: {
      "Access-Control-Allow-Origin": origin,
      Vary: "Origin",
      "Access-Control-Allow-Methods": "GET, POST, DELETE, OPTIONS",
      "Access-Control-Allow-Headers":
        "Authorization, Content-Type, Mcp-Session-Id, MCP-Protocol-Version, Last-Event-ID",
      "Access-Control-Max-Age": "86400",
    },
  });
}

function parseBearerToken(authorization: string | null): string | null {
  if (!authorization) {
    return null;
  }
  const match = /^Bearer\s+(.+)$/i.exec(authorization.trim());
  const token = match?.[1]?.trim();
  return token ? token : null;
}

async function readParsedBody(request: Request): Promise<unknown> {
  if (["GET", "HEAD", "DELETE"].includes(request.method)) {
    return undefined;
  }
  try {
    return await request.json();
  } catch {
    return undefined;
  }
}

function isAuthFailure(error: unknown): boolean {
  if (error instanceof McpAuthError) {
    return true;
  }
  return error instanceof McpApiError && error.status === 401;
}

export function createMcpHttpHandler(options: CreateMcpHttpHandlerOptions) {
  const { apiOrigin, sql, fetchImpl } = options;
  const allowedOrigins = new Set(options.allowedOrigins ?? []);

  async function serve(request: Request, origin: string | null): Promise<Response> {
    const bearer = parseBearerToken(request.headers.get("Authorization"));
    if (!bearer) {
      return unauthorizedResponse();
    }

    const session = new SessionStore({ apiOrigin, fetchImpl });
    try {
      await session.authenticateWithAccessToken(bearer);
    } catch (error) {
      if (isAuthFailure(error)) {
        return unauthorizedResponse();
      }
      throw error;
    }

    const catalog = assembleMcpCatalog({ session, sql });
    const mcpHandler = createMcpHandler(() => createMcpServer(catalog));
    const parsedBody = await readParsedBody(request);

    const response = await mcpHandler.fetch(request, {
      authInfo: { token: bearer, clientId: "networthdb", scopes: [] },
      parsedBody,
    });

    const headers = new Headers(response.headers);
    if (origin !== null) {
      headers.set("Access-Control-Allow-Origin", origin);
      headers.append("Vary", "Origin");
    }
    return new Response(response.body, {
      status: response.status,
      statusText: response.statusText,
      headers,
    });
  }

  return async (request: Request): Promise<Response> => {
    const url = new URL(request.url);

    if (url.pathname === "/health" && request.method === "GET") {
      return Response.json({ status: "ok" });
    }

    const origin = request.headers.get("Origin");
    if (origin !== null && !allowedOrigins.has(origin)) {
      return originNotAllowedResponse();
    }

    if (url.pathname === "/mcp" && request.method === "OPTIONS") {
      return origin === null ? new Response(null, { status: 204 }) : corsPreflightResponse(origin);
    }

    if (url.pathname !== "/mcp") {
      return new Response(JSON.stringify({ error: "not_found" }), {
        status: 404,
        headers: { "Content-Type": "application/json" },
      });
    }

    return serve(request, origin);
  };
}
