import type { AuthService } from "@ndb/core";
import { TooManyRequestsError } from "@ndb/core";
import type { Context, MiddlewareHandler } from "hono";
import { getConnInfo } from "hono/bun";

// Each trusted proxy appends the address it saw, so the client is `proxyHops` entries from the
// right. Entries further left are supplied by the client and cannot be trusted.
function forwardedIp(c: Context, proxyHops: number): string | undefined {
  if (proxyHops === 0) {
    return undefined;
  }

  const chain = (c.req.header("X-Forwarded-For") ?? "")
    .split(",")
    .map((entry) => entry.trim())
    .filter(Boolean);
  return chain[chain.length - proxyHops];
}

function peerIp(c: Context): string {
  try {
    const address = getConnInfo(c).remote.address;
    if (address) {
      return address;
    }
  } catch {
    // Unit tests and some fetch adapters have no TCP peer.
  }

  return "unknown";
}

export function rateLimit(
  auth: Pick<AuthService, "allowRequest">,
  proxyHops: number
): MiddlewareHandler {
  return async (c, next) => {
    const allowed = await auth.allowRequest(forwardedIp(c, proxyHops) ?? peerIp(c));
    if (!allowed) {
      throw new TooManyRequestsError("Too many requests.");
    }

    await next();
  };
}
