import { describe, expect, test } from "bun:test";
import { shouldClearSession } from "@web/contexts/Auth/bootstrap";
import { ApiError } from "@web/utils/api/types";

describe("shouldClearSession", () => {
  test("keeps refresh token on 429 rate limit", () => {
    expect(shouldClearSession(new ApiError(429, "rate limited"))).toBe(false);
  });

  test("keeps refresh token on 5xx server errors", () => {
    expect(shouldClearSession(new ApiError(500, "server error"))).toBe(false);
    expect(shouldClearSession(new ApiError(503, "unavailable"))).toBe(false);
  });

  test("clears session on 401 invalid refresh", () => {
    expect(shouldClearSession(new ApiError(401, "unauthorized"))).toBe(true);
  });

  test("clears session on other client errors", () => {
    expect(shouldClearSession(new ApiError(403, "forbidden"))).toBe(true);
  });

  test("clears session on non-API errors", () => {
    expect(shouldClearSession(new Error("not authenticated"))).toBe(true);
  });
});
