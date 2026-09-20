import {
  API,
  apiPath,
  loginSchema,
  meDetailsSchema,
  parseLoginResponse,
  patchMeSchema,
  SESSION_EXPIRED_CODE,
  sessionTokenSchema,
  userListSchema,
  userSchema,
  vaultSlotSchema,
  vaultSlotsSchema,
} from "@ndb/platform";
import { clearRefreshToken, readRefreshToken, writeRefreshToken } from "@web/contexts/Auth/storage";
import { type ApiRequestOptions, apiRequest } from "@web/utils/api/client";
import {
  clearSessionTokenCache,
  readCachedSessionToken,
  writeSessionTokenCache,
} from "@web/utils/api/routes/auth/tokens";
import type {
  ListUsersParams,
  ListUsersResponse,
  LoginResult,
  MeResponse,
  PatchMePayload,
  RecoveryEmailPayload,
  RegisterUserPayload,
  RegisterUserResponse,
  TokenPair,
  VaultInitializePayload,
  VaultSlot,
  VaultSlotPayload,
} from "@web/utils/api/routes/auth/types";
import { ApiError } from "@web/utils/api/types";

export {
  collectWebAuthnMfaProof,
  deleteWebAuthnCredential,
  listWebAuthnCredentials,
  mfaVerify,
  parseOtpauthSecret,
  recoveryClear,
  recoveryGenerate,
  totpBegin,
  totpConfirm,
  totpDisable,
  webauthnLoginBegin,
  webauthnLoginFinish,
  webauthnRegisterBegin,
  webauthnRegisterFinish,
} from "@web/utils/api/routes/auth/mfa";

export {
  clearSessionTokenCache,
  writeSessionTokenCache,
} from "@web/utils/api/routes/auth/tokens";

let refreshInFlight: Promise<TokenPair> | null = null;
// Set when this tab signs out. A refresh still in flight must not put tokens back afterwards.
let ended = false;
let onSessionLost: (() => void) | null = null;

/** Clears in-memory session token cache and any in-flight refresh (for tests). */
export function resetAuthSessionState(): void {
  refreshInFlight = null;
  ended = false;
  onSessionLost = null;
  clearSessionTokenCache();
}

export function applyTokenPair(tokens: TokenPair): void {
  if (ended) {
    return;
  }
  writeRefreshToken(tokens.refreshToken);
  writeSessionTokenCache(tokens);
}

/** Drops this tab's tokens for good; nothing can store new ones until the page reloads. */
export function endSession(): void {
  ended = true;
  clearRefreshToken();
  clearSessionTokenCache();
}

/** Calls `handler` when the server no longer accepts this tab's session. */
export function watchSession(handler: () => void): void {
  onSessionLost = handler;
}

type Rotated = { spent: string; tokens: TokenPair };

// A duplicated tab starts with a copy of the refresh token. Whichever tab refreshes first shares
// the new pair, so the other does not replay the spent token, which would end the session.
const tabs = typeof BroadcastChannel === "undefined" ? null : new BroadcastChannel("ndb-session");
tabs?.addEventListener("message", (event: MessageEvent<Rotated>) => {
  if (readRefreshToken() === event.data.spent) {
    applyTokenPair(event.data.tokens);
  }
});
// Bun and Node keep the process alive for an open channel; browsers have no `unref`.
(tabs as { unref?: () => void } | null)?.unref?.();

async function rotate(): Promise<TokenPair> {
  // Let a pair shared by another tab land before reading the token to spend.
  await new Promise((resolve) => setTimeout(resolve));
  const refreshToken = readRefreshToken();
  if (!refreshToken) {
    throw new ApiError(401, "Not signed in.");
  }

  const tokens = await refresh(refreshToken);
  applyTokenPair(tokens);
  tabs?.postMessage({ spent: refreshToken, tokens } satisfies Rotated);
  return tokens;
}

export async function refreshSessionToken(): Promise<TokenPair> {
  if (!refreshInFlight) {
    // One tab refreshes at a time, so two tabs holding the same token cannot both spend it.
    const locks = typeof navigator === "undefined" ? undefined : navigator.locks;
    refreshInFlight = (locks ? locks.request("ndb-session-refresh", rotate) : rotate())
      .catch((error: unknown) => {
        if (error instanceof ApiError && error.status === 401) {
          onSessionLost?.();
        }
        throw error;
      })
      .finally(() => {
        refreshInFlight = null;
      });
  }

  return refreshInFlight;
}

export async function getSessionToken(): Promise<string> {
  const cached = readCachedSessionToken();
  if (cached) {
    return cached;
  }
  const tokens = await refreshSessionToken();
  return tokens.sessionToken;
}

export async function login(username: string, password: string): Promise<LoginResult> {
  const normalizedUsername = username.trim().toLowerCase();
  const envelope = await apiRequest(API.auth.session.login, {
    method: "POST",
    body: { username: normalizedUsername, password },
    schema: loginSchema,
  });
  return parseLoginResponse(envelope.data);
}

async function refresh(refreshToken: string): Promise<TokenPair> {
  const response = await apiRequest(API.auth.session.refresh, {
    method: "POST",
    body: { refreshToken },
    schema: sessionTokenSchema,
  });
  return response.data;
}

export async function logout(): Promise<void> {
  await withSessionToken(async (sessionToken) => {
    await apiRequest(API.auth.session.logout, { method: "POST", sessionToken });
  });
  clearSessionTokenCache();
}

export async function fetchMe(sessionToken: string): Promise<MeResponse> {
  const response = await apiRequest(API.users.me.get, {
    sessionToken,
    schema: meDetailsSchema,
  });
  return response.data;
}

export async function withSessionToken<T>(fn: (sessionToken: string) => Promise<T>): Promise<T> {
  const sessionToken = await getSessionToken();
  try {
    return await fn(sessionToken);
  } catch (error) {
    // Only an expired session is worth a refresh. Any other 401 (a wrong password, a missing
    // multifactor step) would fail the same way again and count twice against lockout.
    if (error instanceof ApiError && error.code === SESSION_EXPIRED_CODE) {
      clearSessionTokenCache();
      const retryToken = await getSessionToken();
      return fn(retryToken);
    }
    throw error;
  }
}

/** An API request as the signed-in user; refreshes the session token once if it expired. */
export function authedRequest<T = unknown>(
  path: string,
  options: Omit<ApiRequestOptions<T>, "sessionToken"> = {}
): Promise<T> {
  return withSessionToken((sessionToken) => apiRequest(path, { ...options, sessionToken }));
}

export async function listUsers(params: ListUsersParams = {}): Promise<ListUsersResponse> {
  return authedRequest(API.users.list, {
    params: {
      limit: params.pagination?.limit,
      offset: params.pagination?.offset,
      multifactorEnabled: params.filters?.multifactorEnabled,
      role: params.filters?.role || undefined,
      search: params.search || undefined,
    },
    schema: userListSchema,
  });
}

export async function registerUser(payload: RegisterUserPayload): Promise<RegisterUserResponse> {
  const response = await authedRequest(API.users.create, {
    method: "POST",
    body: payload,
    schema: userSchema,
  });
  return response.data;
}

export async function deleteUser(id: string): Promise<void> {
  await authedRequest(apiPath(API.users.delete, { userId: id }), { method: "DELETE" });
}

function isTokenPair(value: unknown): value is TokenPair {
  return (
    typeof value === "object" &&
    value !== null &&
    "sessionToken" in value &&
    typeof (value as TokenPair).sessionToken === "string"
  );
}

export async function initializeVault(
  sessionToken: string,
  payload: VaultInitializePayload
): Promise<VaultSlot[]> {
  const response = await apiRequest(API.users.me.vault.initialize, {
    method: "POST",
    sessionToken,
    body: payload,
    schema: vaultSlotsSchema,
  });
  return response.data.vaultSlots;
}

export async function createVaultSlot(
  sessionToken: string,
  payload: VaultSlotPayload
): Promise<VaultSlot> {
  const response = await apiRequest(API.users.me.vault.slots.create, {
    method: "POST",
    sessionToken,
    body: payload,
    schema: vaultSlotSchema,
  });
  return response.data;
}

export async function deleteVaultSlot(
  sessionToken: string,
  slotID: string,
  payload?: { password?: string }
): Promise<void> {
  await apiRequest(apiPath(API.users.me.vault.slots.delete, { slotId: slotID }), {
    method: "DELETE",
    sessionToken,
    body: payload,
  });
}

export async function patchMeWithToken(
  sessionToken: string,
  payload: PatchMePayload
): Promise<TokenPair | null> {
  const response = await apiRequest(API.users.me.patch, {
    method: "PATCH",
    sessionToken,
    body: payload,
    schema: patchMeSchema,
  });
  const data = response.data;
  if (isTokenPair(data)) {
    applyTokenPair(data);
    return data;
  }
  return null;
}

export async function setRecoveryEmail(payload: RecoveryEmailPayload): Promise<MeResponse> {
  return withSessionToken(async (sessionToken) => {
    await patchMeWithToken(sessionToken, {
      recoveryEmail: payload.recoveryEmail,
      currentPassword: payload.currentPassword,
    });
    return fetchMe(sessionToken);
  });
}

export async function clearRecoveryEmail(payload: {
  currentPassword: string;
}): Promise<MeResponse> {
  return withSessionToken(async (sessionToken) => {
    await patchMeWithToken(sessionToken, {
      recoveryEmail: null,
      currentPassword: payload.currentPassword,
    });
    return fetchMe(sessionToken);
  });
}
