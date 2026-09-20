import type { AuthEnv } from "@api/config/hono-env";
import { rateLimit } from "@ndb/middleware";
import type { MiddlewareHandler } from "hono";

export function withRateLimit(): MiddlewareHandler<AuthEnv> {
  return async (c, next) => {
    const { proxyHops } = c.get("config").auth.security;
    await rateLimit(c.get("services").authService, proxyHops)(c, next);
  };
}
