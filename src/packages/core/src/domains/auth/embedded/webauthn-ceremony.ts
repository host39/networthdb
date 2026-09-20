type WebAuthnCeremonyKind = "registration" | "authentication";

type WebAuthnCeremonyBlob = {
  kind: WebAuthnCeremonyKind;
  options: Record<string, unknown>;
};

export function encodeCeremony(blob: WebAuthnCeremonyBlob): Buffer {
  return Buffer.from(JSON.stringify(blob), "utf8");
}

export function decodeCeremony(data: Buffer): WebAuthnCeremonyBlob {
  const parsed = JSON.parse(data.toString("utf8")) as WebAuthnCeremonyBlob;
  if (!parsed.kind || !parsed.options) {
    throw new Error("core.auth.webauthn.ceremony.invalid.blob");
  }

  return parsed;
}
