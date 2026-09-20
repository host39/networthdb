import type { AdvancedRecoveryContextApi } from "@ndb/platform";
import { API, advCtxSchema, messageSchema, webauthnSessionSchema } from "@ndb/platform";
import { type AuthenticationResponseJSON, startAuthentication } from "@simplewebauthn/browser";
import { apiRequest } from "@web/utils/api/client";
import { toRequestOptions } from "@web/utils/api/routes/auth/mfa";

export async function beginPasswordReset(username: string, email: string): Promise<void> {
  await apiRequest(API.auth.recovery.password.begin, {
    method: "POST",
    body: { username, email },
    schema: messageSchema,
  });
}

export async function completePasswordReset(body: {
  token: string;
  newPassword: string;
  totp?: string;
  recoveryCode?: string;
  webauthnSessionId?: string;
  webauthnResponse?: Record<string, unknown>;
}): Promise<void> {
  await apiRequest(API.auth.recovery.password.complete, {
    method: "POST",
    body: {
      token: body.token,
      newPassword: body.newPassword,
      totp: body.totp,
      recoveryCode: body.recoveryCode,
      webauthnSessionId: body.webauthnSessionId,
      webauthnResponse: body.webauthnResponse,
    },
  });
}

export async function beginAdvancedRecovery(username: string, email: string): Promise<void> {
  await apiRequest(API.auth.recovery.advanced.begin, {
    method: "POST",
    body: { username, email },
    schema: messageSchema,
  });
}

export async function readAdvancedRecoveryContext(
  token: string
): Promise<AdvancedRecoveryContextApi> {
  const response = await apiRequest(API.auth.recovery.advanced.context, {
    method: "POST",
    body: { token },
    schema: advCtxSchema,
  });
  return response.data;
}

export async function completeAdvancedRecovery(body: {
  token: string;
  newPassword: string;
  phraseVerifier?: string;
  webauthnSessionId?: string;
  webauthnResponse?: AuthenticationResponseJSON;
}): Promise<void> {
  await apiRequest(API.auth.recovery.advanced.complete, { method: "POST", body });
}

/** Asks the browser for a passkey that unlocks this account's vault, as proof for recovery. */
export async function collectRecoveryPasskey(token: string) {
  const begin = await apiRequest(API.auth.recovery.advanced.webauthn, {
    method: "POST",
    body: { token },
    schema: webauthnSessionSchema,
  });
  return {
    webauthnSessionId: begin.data.sessionId,
    webauthnResponse: await startAuthentication({
      optionsJSON: toRequestOptions(begin.data.options),
    }),
  };
}

// Survives the hash being stripped, so a re-render (or React StrictMode) still gets the token.
// Kept per page: the password-reset and advanced-recovery links carry different tokens.
let held: { path: string; token: string } | null = null;

export function readRecoveryToken(): string | null {
  const path = window.location.pathname;
  const token = new URLSearchParams(window.location.hash.replace(/^#/, "")).get("token");
  if (token) {
    held = { path, token };
    // The token is a credential: keep it out of the address bar, history, and later referrers.
    // The router keeps its own data in `history.state`, so that is passed through untouched.
    window.history.replaceState(window.history.state, "", path + window.location.search);
  }
  return held?.path === path ? held.token : null;
}

/** Forget the token once it has been spent. */
export function clearRecoveryToken(): void {
  held = null;
}
