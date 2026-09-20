import { afterEach, describe, expect, test } from "bun:test";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Account } from "@core/domains/account/entities/account";
import { PipelineRun } from "@core/domains/account/statements/entities/pipeline";
import type { Logger } from "@ndb/core";
import type { StatementsEngineConfig } from "@statements/config/runtime";
import { openVaultStore } from "@statements/config/runtime";
import { runPipeline } from "@statements/pipeline/jobs/runner";
import { accountMetadataRelative, statementRelativePath } from "@statements/storage/vault/path";

function silentLogger(): Logger {
  const logger: Logger = {
    debug() {},
    info() {},
    warn() {},
    error() {},
    child() {
      return logger;
    },
  };
  return logger;
}

describe("forced sync clears vault before extract", () => {
  let filestorePath = "";

  afterEach(() => {
    if (filestorePath) {
      rmSync(filestorePath, { recursive: true, force: true });
      filestorePath = "";
    }
  });

  test("removes metadata and statement files when force is true", async () => {
    filestorePath = mkdtempSync(join(tmpdir(), "ndb-force-sync-"));
    const engineConfig: StatementsEngineConfig = {
      filestorePath,
      encryptAtRest: false,
      logLevel: "info",
      environment: "local",
    };

    const account = Account.create({
      userId: "user-1",
      accountType: "credit_card",
      bank: "bob",
      variant: "easy",
      openingDate: "2020-01-01",
      accountNumber: "fixture",
      passwords: [],
    });

    const store = openVaultStore(engineConfig, account.userId, null);
    const metadataRelative = accountMetadataRelative(account.accountType, account.id);
    const pdfRelative = statementRelativePath(account.accountType, account.id, "2024-01", "pdf");
    store.writeBytes(
      metadataRelative,
      Buffer.from(JSON.stringify({ last_fetch_date: "01-06-2024", statements: [] }, null, 2))
    );
    store.writeBytes(pdfRelative, Buffer.from("%PDF-1.4"));

    expect(store.exists(metadataRelative)).toBe(true);
    expect(store.exists(pdfRelative)).toBe(true);

    const pipeline = PipelineRun.createSync({
      jobId: "job-force",
      userId: account.userId,
      account,
      sources: [],
      dataKey: null,
      trace: false,
      force: true,
    });

    await runPipeline(pipeline, engineConfig, silentLogger());

    // Force clears vault files before extract; metadata stage then writes a fresh
    // empty metadata.json (without the prior last_fetch_date).
    expect(store.exists(pdfRelative)).toBe(false);
    expect(store.exists(metadataRelative)).toBe(true);
    const metadata = JSON.parse(store.readBytes(metadataRelative)?.toString("utf8") ?? "{}") as {
      last_fetch_date: string | null;
      statements: unknown[];
      statement_count: number;
    };
    expect(metadata.last_fetch_date).toBeNull();
    expect(metadata.statements).toEqual([]);
    expect(metadata.statement_count).toBe(0);
  });

  test("leaves vault files when force is false", async () => {
    filestorePath = mkdtempSync(join(tmpdir(), "ndb-force-sync-off-"));
    const engineConfig: StatementsEngineConfig = {
      filestorePath,
      encryptAtRest: false,
      logLevel: "info",
      environment: "local",
    };

    const account = Account.create({
      userId: "user-1",
      accountType: "credit_card",
      bank: "bob",
      variant: "easy",
      openingDate: "2020-01-01",
      accountNumber: "fixture",
      passwords: [],
    });

    const store = openVaultStore(engineConfig, account.userId, null);
    const metadataRelative = accountMetadataRelative(account.accountType, account.id);
    store.writeBytes(
      metadataRelative,
      Buffer.from(JSON.stringify({ last_fetch_date: "01-06-2024", statements: [] }, null, 2))
    );

    const pipeline = PipelineRun.createSync({
      jobId: "job-normal",
      userId: account.userId,
      account,
      sources: [],
      dataKey: null,
      trace: false,
      force: false,
    });

    await runPipeline(pipeline, engineConfig, silentLogger());

    expect(store.exists(metadataRelative)).toBe(true);
  });
});
