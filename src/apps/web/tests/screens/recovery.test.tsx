import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { API } from "@ndb/platform";
import { cleanup, fireEvent, screen } from "@testing-library/react";
import { renderApp, serve } from "@tests/web/screens/app";
import { resetSessionStorage } from "@tests/web/setup";
import { path } from "@web/router/path";
import RecoveryAdvancedPage from "@web/routes/recovery/advanced/page";
import { resetAuthSessionState } from "@web/utils/api/routes/auth";
import { clearRecoveryToken } from "@web/utils/api/routes/auth/recovery";
import { createVault, wrapDEKForSlot } from "@web/utils/crypto/vault/slots";

const realFetch = globalThis.fetch;
const PHRASE =
  "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
const CONTEXT = `POST ${API.auth.recovery.advanced.context}`;
const COMPLETE = `POST ${API.auth.recovery.advanced.complete}`;

async function phraseContext() {
  const { dek } = await createVault("a long vault passphrase");
  const wrapped = await wrapDEKForSlot(dek, "recovery_phrase", PHRASE);
  return {
    verifier: wrapped.verifier,
    context: {
      vaultInitialized: true,
      vaultRecoveryMethods: ["recovery_phrase"],
      vaultSlots: [
        {
          id: crypto.randomUUID(),
          slotType: "recovery_phrase",
          salt: wrapped.salt,
          wrapBlob: wrapped.wrapBlob,
          credentialId: null,
          label: "",
        },
      ],
    },
  };
}

function open(hash: string) {
  window.history.replaceState(null, "", `${path.recovery.advanced}${hash}`);
  renderApp(path.recovery.advanced, path.recovery.advanced, <RecoveryAdvancedPage />);
}

function fill(id: string, value: string) {
  const input = document.getElementById(id);
  if (!input) {
    throw new Error(`missing field ${id}`);
  }
  fireEvent.change(input, { target: { value } });
}

async function submit(phrase: string) {
  await screen.findByRole("button", { name: "Complete Recovery" });
  fill("advanced-recovery-phrase", phrase);
  fill("advanced-new-password", "new-password-123");
  fill("advanced-confirm-password", "new-password-123");
  fireEvent.click(screen.getByRole("button", { name: "Complete Recovery" }));
}

beforeEach(() => {
  resetAuthSessionState();
  resetSessionStorage();
  clearRecoveryToken();
});

afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

describe("advanced recovery page", () => {
  test("a link without a token is rejected without calling the server", async () => {
    const calls = serve({});
    open("");

    expect(await screen.findByText("Invalid recovery link")).toBeTruthy();
    expect(calls.filter((call) => call === CONTEXT)).toEqual([]);
  });

  test("a spent or expired link shows the invalid-link page", async () => {
    serve({ [CONTEXT]: () => ({ status: 400, body: { error: "Recovery token has expired." } }) });
    open("#token=spent");

    expect(await screen.findByText("Invalid recovery link")).toBeTruthy();
  });

  test("the token is taken out of the address bar", async () => {
    const { context } = await phraseContext();
    serve({ [CONTEXT]: () => ({ status: 200, body: { data: context } }) });
    open("#token=secret-token");

    await screen.findByRole("button", { name: "Complete Recovery" });
    expect(window.location.href).not.toContain("secret-token");
  });

  test("a wrong phrase is caught in the browser and never sent", async () => {
    const { context } = await phraseContext();
    const calls = serve({ [CONTEXT]: () => ({ status: 200, body: { data: context } }) });
    open("#token=good");

    await submit("legal winner thank year wave sausage worth useful legal winner thank yellow");

    expect(
      await screen.findByText("That recovery phrase does not match this account.", undefined, {
        timeout: 10_000,
      })
    ).toBeTruthy();
    expect(calls).not.toContain(COMPLETE);
  }, 30_000);

  test("the right phrase sends its verifier, never the phrase, and completes", async () => {
    const { context, verifier } = await phraseContext();
    let sent: Record<string, unknown> = {};
    serve({
      [CONTEXT]: () => ({ status: 200, body: { data: context } }),
      [COMPLETE]: (body) => {
        sent = body;
        return { status: 204 };
      },
    });
    open("#token=good");

    await submit(PHRASE);

    expect(
      await screen.findByText("Account recovered", undefined, { timeout: 10_000 })
    ).toBeTruthy();
    expect(sent).toEqual({
      token: "good",
      newPassword: "new-password-123",
      phraseVerifier: verifier,
    });
    expect(JSON.stringify(sent)).not.toContain("abandon");
  }, 30_000);

  test("an account with only a passkey is offered the passkey, not a phrase box", async () => {
    serve({
      [CONTEXT]: () => ({
        status: 200,
        body: {
          data: { vaultInitialized: true, vaultRecoveryMethods: ["webauthn_prf"], vaultSlots: [] },
        },
      }),
    });
    open("#token=good");

    await screen.findByRole("button", { name: "Complete Recovery" });
    expect(document.getElementById("advanced-recovery-phrase")).toBeNull();
    expect(screen.queryByText("Use a recovery phrase instead")).toBeNull();
  });
});
