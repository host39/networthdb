import { mock } from "bun:test";
import { API } from "@ndb/platform";
import { render } from "@testing-library/react";
import { RequireAuth } from "@web/components/Layout/RequireAuth";
import { AuthProvider } from "@web/contexts/Auth/Context";
import { NotificationProvider } from "@web/contexts/Notifications/Context";
import { Toasts } from "@web/contexts/Notifications/Toasts";
import { path } from "@web/router/path";
import type { MeResponse } from "@web/utils/api/routes/auth/types";
import { createVault } from "@web/utils/crypto/vault/slots";
import type { ReactNode } from "react";
import { MemoryRouter, Outlet, Route, Routes } from "react-router-dom";

type Handler = (body: Record<string, unknown>) => { status: number; body?: unknown };

/** Replaces `fetch` with a table of `"METHOD /path"` handlers; anything else answers 404. */
export function serve(handlers: Record<string, Handler>) {
  const calls: string[] = [];
  globalThis.fetch = mock(async (input: string | URL | Request, init?: RequestInit) => {
    const key = `${init?.method ?? "GET"} ${new URL(String(input)).pathname}`;
    calls.push(key);
    const handler = handlers[key];
    const body = typeof init?.body === "string" ? JSON.parse(init.body) : {};
    const result = handler ? handler(body) : { status: 404, body: { error: "Not found" } };
    return new Response(result.body === undefined ? null : JSON.stringify(result.body), {
      status: result.status,
      headers: { "Content-Type": "application/json" },
    });
  }) as unknown as typeof fetch;
  return calls;
}

export const TOKENS = { sessionToken: "session-1", refreshToken: "refresh-1", expiresIn: 900 };

export const UNAUTHORIZED = { status: 401, body: { error: "Unauthorized", code: "UNAUTHORIZED" } };

export function user(overrides: Partial<MeResponse> = {}): MeResponse {
  return {
    id: crypto.randomUUID(),
    username: "alice",
    role: "user",
    multifactorEnabled: false,
    multifactorMethods: [],
    recoveryCodesEnabled: false,
    recoveryEmailEnabled: false,
    recoveryEmailSetAt: null,
    vaultInitialized: false,
    vaultSlots: [],
    displayName: null,
    clientSettings: null,
    ...overrides,
  };
}

/** A user whose vault opens with `passphrase`. */
export async function userWithVault(passphrase: string): Promise<MeResponse> {
  const { slot } = await createVault(passphrase);
  return user({
    vaultInitialized: true,
    vaultSlots: [
      { id: crypto.randomUUID(), slotType: "passphrase", ...slot, credentialId: null, label: "" },
    ],
  });
}

/** Handlers for a password sign-in as `me`. */
export function signIn(me: MeResponse): Record<string, Handler> {
  return {
    [`POST ${API.auth.session.login}`]: (body) =>
      body.password === "password123" ? { status: 200, body: { data: TOKENS } } : UNAUTHORIZED,
    [`GET ${API.users.me.get}`]: () => ({ status: 200, body: { data: me } }),
    [`POST ${API.auth.session.logout}`]: () => ({ status: 204 }),
  };
}

function Shell() {
  return (
    <NotificationProvider>
      <Outlet />
      <Toasts />
    </NotificationProvider>
  );
}

/** Renders one public page at `at`, with a stand-in home page behind the sign-in guard. */
export function renderApp(at: string, pagePath: string, page: ReactNode) {
  return render(
    <MemoryRouter initialEntries={[at]}>
      <AuthProvider>
        <Routes>
          <Route element={<Shell />}>
            <Route path={pagePath} element={page} />
          </Route>
          <Route element={<RequireAuth />}>
            <Route path={path.home} element={<p>Home page</p>} />
          </Route>
        </Routes>
      </AuthProvider>
    </MemoryRouter>
  );
}
