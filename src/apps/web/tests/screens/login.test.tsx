import { afterEach, beforeEach, describe, expect, spyOn, test } from "bun:test";
import { API } from "@ndb/platform";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import {
  renderApp,
  serve,
  signIn,
  UNAUTHORIZED,
  user,
  userWithVault,
} from "@tests/web/screens/app";
import { resetSessionStorage } from "@tests/web/setup";
import { useAuth } from "@web/contexts/Auth/Context";
import { readRefreshToken, writeLoginNotice, writeRefreshToken } from "@web/contexts/Auth/storage";
import { path } from "@web/router/path";
import LoginPage from "@web/routes/login/page";
import {
  clearSessionTokenCache,
  getSessionToken,
  resetAuthSessionState,
} from "@web/utils/api/routes/auth";
import { clearDEK, readDEK } from "@web/utils/crypto/session";

const realFetch = globalThis.fetch;

// The sign-in page plus the sign-out that Settings runs after an MFA change.
function SignOutAfterMfaChange() {
  const { status, logout } = useAuth();
  if (status === "authenticated") {
    return (
      <button type="button" onClick={() => void logout("mfa_changed")}>
        Sign out
      </button>
    );
  }
  return <LoginPage />;
}
const PASSPHRASE = "a long vault passphrase";

function field(id: string): HTMLInputElement {
  const input = document.getElementById(id);
  if (!(input instanceof HTMLInputElement)) {
    throw new Error(`missing input ${id}`);
  }
  return input;
}

async function submitCredentials(password: string) {
  await screen.findByRole("button", { name: "Login" });
  fireEvent.change(field("login-username"), { target: { value: "alice" } });
  fireEvent.change(field("login-password"), { target: { value: password } });
  fireEvent.click(screen.getByRole("button", { name: "Login" }));
}

async function unlock(passphrase: string) {
  await waitFor(() => field("vault-unlock-password"));
  fireEvent.change(field("vault-unlock-password"), { target: { value: passphrase } });
  fireEvent.click(screen.getByRole("button", { name: "Unlock" }));
}

function stubReload() {
  return spyOn(window.location, "replace").mockImplementation(() => {});
}

beforeEach(() => {
  resetAuthSessionState();
  resetSessionStorage();
});

afterEach(async () => {
  cleanup();
  globalThis.fetch = realFetch;
  await clearDEK();
});

describe("sign-in page", () => {
  test("a wrong password is reported and nothing is stored", async () => {
    serve(signIn(user()));
    renderApp(path.login, path.login, <LoginPage />);

    await submitCredentials("wrong-password");

    expect(await screen.findByText("Invalid username or password.")).toBeTruthy();
    expect(readRefreshToken()).toBeNull();
  });

  test("a new account is taken to vault setup, not into the app", async () => {
    serve(signIn(user()));
    renderApp(path.login, path.login, <LoginPage />);

    await submitCredentials("password123");

    expect(await screen.findByText("Sign out and use another account")).toBeTruthy();
    expect(screen.queryByText("Home page")).toBeNull();
    expect(document.getElementById("vault-unlock-password")).toBeNull();
  });

  test("vault setup needs the recovery phrase saved and sends keys, never the secrets", async () => {
    let me = user();
    let sent: { slots: Array<Record<string, unknown>> } = { slots: [] };
    serve({
      ...signIn(me),
      [`GET ${API.users.me.get}`]: () => ({ status: 200, body: { data: me } }),
      [`POST ${API.users.me.vault.initialize}`]: (body) => {
        sent = body as typeof sent;
        me = {
          ...me,
          vaultInitialized: true,
          vaultSlots: sent.slots.map((slot) => ({
            id: crypto.randomUUID(),
            slotType: slot.slotType as "passphrase",
            salt: String(slot.salt),
            wrapBlob: String(slot.wrapBlob),
            credentialId: null,
            label: "",
          })),
        };
        return { status: 201, body: { data: { vaultSlots: me.vaultSlots } } };
      },
    });
    renderApp(path.login, path.login, <LoginPage />);
    await submitCredentials("password123");

    await waitFor(() => field("vault-setup-passphrase"));
    fireEvent.change(field("vault-setup-passphrase"), { target: { value: PASSPHRASE } });
    fireEvent.change(field("vault-setup-confirm"), { target: { value: PASSPHRASE } });
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));

    await screen.findByText("Save Your Recovery Phrase");
    fireEvent.click(screen.getByRole("button", { name: "Create Vault" }));
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(sent.slots).toEqual([]);

    fireEvent.click(screen.getByRole("checkbox"));
    fireEvent.click(screen.getByRole("button", { name: "Create Vault" }));

    expect(await screen.findByText("Home page", undefined, { timeout: 15_000 })).toBeTruthy();
    expect(sent.slots.map((slot) => slot.slotType)).toEqual(["passphrase", "recovery_phrase"]);
    expect(String(sent.slots[1]?.verifier)).toHaveLength(43);
    expect(JSON.stringify(sent)).not.toContain(PASSPHRASE);
  }, 30_000);

  test("the app opens only after the vault is unlocked", async () => {
    serve(signIn(await userWithVault(PASSPHRASE)));
    renderApp(path.login, path.login, <LoginPage />);

    await submitCredentials("password123");
    await unlock("not the passphrase");

    expect(
      await screen.findByText("That did not unlock your vault. Check it and try again.")
    ).toBeTruthy();
    expect(screen.queryByText("Home page")).toBeNull();
    expect(await readDEK()).toBeNull();

    await unlock(PASSPHRASE);

    expect(await screen.findByText("Home page", undefined, { timeout: 10_000 })).toBeTruthy();
    expect(await readDEK()).not.toBeNull();
  }, 30_000);

  test("signing out tells the server, drops the tokens, and reloads into sign-in", async () => {
    const calls = serve(signIn(await userWithVault(PASSPHRASE)));
    const reload = stubReload();
    renderApp(path.login, path.login, <LoginPage />);
    await submitCredentials("password123");
    fireEvent.click(await screen.findByText("Sign out and use another account"));
    expect(readRefreshToken()).toBe("refresh-1");

    await waitFor(() => expect(reload).toHaveBeenCalledWith(path.login));
    expect(calls).toContain(`POST ${API.auth.session.logout}`);
    expect(readRefreshToken()).toBeNull();
    reload.mockRestore();
  });

  test("a session the server ended sends the user back to sign-in with a notice", async () => {
    const handlers = signIn(await userWithVault(PASSPHRASE));
    serve({ ...handlers, [`POST ${API.auth.session.refresh}`]: () => UNAUTHORIZED });
    const reload = stubReload();
    renderApp(path.login, path.login, <LoginPage />);
    await submitCredentials("password123");
    await unlock(PASSPHRASE);
    await screen.findByText("Home page", undefined, { timeout: 10_000 });

    clearSessionTokenCache();
    await getSessionToken().catch(() => undefined);

    await waitFor(() => expect(reload).toHaveBeenCalledWith(path.login));
    expect(readRefreshToken()).toBeNull();
    expect(await readDEK()).toBeNull();
    expect(sessionStorage.getItem("ndb_login_notice")).toBe("session_ended");
    reload.mockRestore();
  }, 30_000);

  test("a session refused on page load lands on sign-in with the session-ended notice", async () => {
    serve({ [`POST ${API.auth.session.refresh}`]: () => UNAUTHORIZED });
    writeRefreshToken("ended-elsewhere");
    renderApp(path.home, path.login, <LoginPage />);

    expect(await screen.findByText("Your session ended. Sign in again to continue.")).toBeTruthy();
    expect(screen.queryByText("Home page")).toBeNull();
    expect(readRefreshToken()).toBeNull();
  });

  test("signing out after an MFA change keeps that reason, even though the session is gone", async () => {
    const expired = {
      status: 401,
      body: { error: "Unauthorized", code: "SESSION_EXPIRED" },
    };
    serve({
      ...signIn(await userWithVault(PASSPHRASE)),
      [`POST ${API.auth.session.logout}`]: () => expired,
      [`POST ${API.auth.session.refresh}`]: () => UNAUTHORIZED,
    });
    const reload = stubReload();
    renderApp(path.login, path.login, <SignOutAfterMfaChange />);
    await submitCredentials("password123");

    fireEvent.click(await screen.findByRole("button", { name: "Sign out" }));

    await waitFor(() => expect(reload).toHaveBeenCalled());
    await new Promise((resolve) => setTimeout(resolve, 50));
    // One exit only: a second one, from the request that failed, would race this reason.
    expect(reload).toHaveBeenCalledTimes(1);
    expect(sessionStorage.getItem("ndb_login_notice")).toBe("mfa_changed");
    reload.mockRestore();
  });

  test("the reason for landing on sign-in is shown once", async () => {
    serve({});
    writeLoginNotice("session_ended");
    renderApp(path.login, path.login, <LoginPage />);

    expect(await screen.findByText("Your session ended. Sign in again to continue.")).toBeTruthy();
    expect(sessionStorage.getItem("ndb_login_notice")).toBeNull();
  });
});
