import { afterEach, describe, expect, test } from "bun:test";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { ensureEngineDirectories } from "@statements/config/runtime";
import { VaultStore } from "@statements/storage/vault/store";

const DATA_KEY = Buffer.from(
  "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
  "hex"
);

describe("VaultStore", () => {
  let tenantRoot = "";

  afterEach(() => {
    if (tenantRoot) {
      rmSync(tenantRoot, { recursive: true, force: true });
      tenantRoot = "";
    }
  });

  test("plaintext round trip", () => {
    tenantRoot = mkdtempSync(join(tmpdir(), "ndb-vault-plain-"));
    const store = new VaultStore({
      tenantRoot,
      encryptAtRest: false,
      dataKey: null,
    });

    store.writeBytes("FY24-2025/credit_card/acct/2025.pdf", Buffer.from("pdf-bytes"));
    expect(store.readBytes("FY24-2025/credit_card/acct/2025.pdf")?.toString()).toBe("pdf-bytes");
    expect(store.exists("FY24-2025/credit_card/acct/2025.pdf")).toBe(true);
    expect(store.list("FY24-2025")).toEqual(["FY24-2025/credit_card/acct/2025.pdf"]);
  });

  test("encrypted round trip", () => {
    tenantRoot = mkdtempSync(join(tmpdir(), "ndb-vault-enc-"));
    const store = new VaultStore({
      tenantRoot,
      encryptAtRest: true,
      dataKey: DATA_KEY,
    });

    store.writeBytes("FY24-2025/credit_card/acct/2025.pdf", Buffer.from("secret"));
    expect(store.readBytes("FY24-2025/credit_card/acct/2025.pdf")?.toString()).toBe("secret");
    expect(store.exists("FY24-2025/credit_card/acct/2025.pdf")).toBe(true);
  });

  test("missing read returns null", () => {
    tenantRoot = mkdtempSync(join(tmpdir(), "ndb-vault-missing-"));
    const store = new VaultStore({
      tenantRoot,
      encryptAtRest: false,
      dataKey: null,
    });

    expect(store.readBytes("missing/file.txt")).toBeNull();
    expect(store.exists("missing/file.txt")).toBe(false);
  });

  test("encryptAtRest without data key throws", () => {
    tenantRoot = mkdtempSync(join(tmpdir(), "ndb-vault-nokey-"));
    const store = new VaultStore({
      tenantRoot,
      encryptAtRest: true,
      dataKey: null,
    });

    expect(() => store.writeBytes("file.txt", Buffer.from("x"))).toThrow(
      "statements.store.invalid.key-required"
    );
  });

  test("rejects paths outside the vault", () => {
    tenantRoot = mkdtempSync(join(tmpdir(), "ndb-vault-escape-"));
    const store = new VaultStore({ tenantRoot, encryptAtRest: false, dataKey: null });
    const outside = "statements.store.invalid.path-outside-vault";

    expect(() => store.readBytes("../../other-user/.vault/2024.pdf")).toThrow(outside);
    expect(() => store.writeBytes("../escape.pdf", Buffer.from("x"))).toThrow(outside);
    expect(() => store.exists("/etc/passwd")).toThrow(outside);
  });

  test("encrypted store ignores plaintext files", () => {
    tenantRoot = mkdtempSync(join(tmpdir(), "ndb-vault-downgrade-"));
    new VaultStore({ tenantRoot, encryptAtRest: false, dataKey: null }).writeBytes(
      "acct/2025.pdf",
      Buffer.from("planted")
    );
    const store = new VaultStore({ tenantRoot, encryptAtRest: true, dataKey: DATA_KEY });

    expect(store.readBytes("acct/2025.pdf")).toBeNull();
    expect(store.exists("acct/2025.pdf")).toBe(false);
    expect(store.list()).toEqual([]);
  });

  test("encrypted store rejects an unencrypted blob", () => {
    tenantRoot = mkdtempSync(join(tmpdir(), "ndb-vault-blob-"));
    new VaultStore({ tenantRoot, encryptAtRest: false, dataKey: null }).writeBytes(
      "acct/2025.pdf.nwenc",
      Buffer.from("not encrypted")
    );
    const store = new VaultStore({ tenantRoot, encryptAtRest: true, dataKey: DATA_KEY });

    expect(() => store.readBytes("acct/2025.pdf")).toThrow(
      "statements.store.invalid.blob-not-encrypted"
    );
  });

  test("unlink removes the file in both forms", () => {
    tenantRoot = mkdtempSync(join(tmpdir(), "ndb-vault-unlink-"));
    const plain = new VaultStore({ tenantRoot, encryptAtRest: false, dataKey: null });
    const encrypted = new VaultStore({ tenantRoot, encryptAtRest: true, dataKey: DATA_KEY });
    plain.writeBytes("acct/2025.pdf", Buffer.from("old plaintext"));
    encrypted.writeBytes("acct/2025.pdf", Buffer.from("secret"));

    encrypted.unlink("acct/2025.pdf");

    expect(encrypted.exists("acct/2025.pdf")).toBe(false);
    expect(plain.exists("acct/2025.pdf")).toBe(false);
  });
});

describe("ensureEngineDirectories", () => {
  test("refuses a filestore that holds files from the other at-rest mode", () => {
    const filestorePath = mkdtempSync(join(tmpdir(), "ndb-filestore-"));
    const base = { filestorePath, logLevel: "info" as const, environment: "local" as const };
    try {
      new VaultStore({
        tenantRoot: join(filestorePath, "user-1"),
        encryptAtRest: false,
        dataKey: null,
      }).writeBytes("acct/2025.pdf", Buffer.from("plaintext"));

      expect(() => ensureEngineDirectories({ ...base, encryptAtRest: false })).not.toThrow();
      expect(() => ensureEngineDirectories({ ...base, encryptAtRest: true })).toThrow(
        "statements.config.invalid.plaintext-files-in-filestore"
      );
    } finally {
      rmSync(filestorePath, { recursive: true, force: true });
    }
  });
});
