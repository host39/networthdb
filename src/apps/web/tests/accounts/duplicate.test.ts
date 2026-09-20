import { afterEach, describe, expect, test } from "bun:test";
import { API } from "@ndb/platform";
import { serve } from "@tests/web/screens/app";
import { resetSessionStorage } from "@tests/web/setup";
import { createAccount, invalidateAllAccountCaches } from "@web/utils/api/routes/accounts";
import { resetAuthSessionState, writeSessionTokenCache } from "@web/utils/api/routes/auth";
import { ApiError } from "@web/utils/api/types";
import { clearDEK, writeDEK } from "@web/utils/crypto/session";

const realFetch = globalThis.fetch;
const owner = { id: "user-1", vaultSlots: [{ id: "slot-1" }] };

const existing = {
  id: crypto.randomUUID(),
  label: "HDFC Savings",
  accountType: "bank",
  bank: "hdfc",
  variant: null,
  openingDate: "01-01-2020",
  closingDate: "01-01-2024",
  accountNumber: "1234 5678",
  currentBalance: 0,
};

const payload = {
  account_type: "bank",
  bank: "hdfc",
  variant: null,
  account_number: "12345678",
  passwords: [],
  opening_date: "01-01-2025",
  closing_date: null,
} as unknown as Parameters<typeof createAccount>[0];

async function signedIn() {
  const dek = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, true, [
    "encrypt",
    "decrypt",
  ]);
  await writeDEK(dek, owner);
  writeSessionTokenCache({ sessionToken: "session-1", refreshToken: "refresh-1", expiresIn: 900 });
}

afterEach(async () => {
  globalThis.fetch = realFetch;
  invalidateAllAccountCaches();
  resetAuthSessionState();
  resetSessionStorage();
  await clearDEK();
});

describe("creating an account", () => {
  test("a bank and number that already exist (even closed, spaced differently) is refused", async () => {
    await signedIn();
    const calls = serve({
      [`GET ${API.accounts.list}`]: () => ({ status: 200, body: { items: [existing], total: 1 } }),
    });

    const error = await createAccount(payload).catch((caught: unknown) => caught);

    expect(error).toBeInstanceOf(ApiError);
    expect((error as ApiError).field).toBe("accountNumber");
    expect(calls).not.toContain(`POST ${API.accounts.create}`);
  });
});
