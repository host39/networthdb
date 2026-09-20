import { describe, expect, mock, test } from "bun:test";

const RAW_ID = Buffer.from([0xfa, 0x01, 0x7e, 0x00, 0xff, 0x10]);

// Only registration is replaced; bun keeps module mocks for the whole run, so every other
// export stays the real library for the other test files.
const library = await import("@simplewebauthn/server");
mock.module("@simplewebauthn/server", () => ({
  ...library,
  verifyRegistrationResponse: async () => ({
    verified: true,
    registrationInfo: {
      credential: {
        id: RAW_ID.toString("base64url"),
        publicKey: new Uint8Array([1, 2, 3]),
        counter: 0,
        transports: ["usb"],
      },
      credentialDeviceType: "singleDevice",
      credentialBackedUp: false,
    },
  }),
}));

const { createWebAuthnRelyingParty } = await import("@auth/crypto/webauthn");

describe("WebAuthn relying party", () => {
  test("stores the passkey id as the bytes the authenticator sends at sign-in", async () => {
    const party = createWebAuthnRelyingParty({
      rpId: "localhost",
      rpDisplayName: "NetworthDB",
      rpOrigins: ["http://localhost:3000"],
    });

    const registered = await party.verifyRegistration({ challenge: "c" }, {});

    // At sign-in the browser reports the same id as base64url; the stored id must match it.
    expect(
      registered.credentialId.equals(Buffer.from(RAW_ID.toString("base64url"), "base64url"))
    ).toBe(true);
  });
});
