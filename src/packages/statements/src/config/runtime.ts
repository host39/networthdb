import { chmodSync, existsSync, lstatSync, mkdirSync, readdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { AppEnv } from "@ndb/core";
import type { LogLevel } from "@ndb/logger";
import { NWENC_SUFFIX, VAULT_DIR, VaultStore } from "@statements/storage/vault/store";

export type StatementsEngineConfig = {
  filestorePath: string;
  encryptAtRest: boolean;
  logLevel: LogLevel;
  environment: AppEnv;
};

const EPHEMERAL_DIR_NAME = "networthdb-ephemeral";

export function ephemeralPath(): string {
  return join(tmpdir(), EPHEMERAL_DIR_NAME);
}

export function tenantRoot(filestorePath: string, userId: string): string {
  return join(filestorePath, userId);
}

export function openVaultStore(
  config: StatementsEngineConfig,
  userId: string,
  dataKey: Buffer | null
): VaultStore {
  if (config.encryptAtRest && !dataKey) {
    throw new Error("statements.store.invalid.key-required");
  }

  return new VaultStore({
    tenantRoot: tenantRoot(config.filestorePath, userId),
    encryptAtRest: config.encryptAtRest,
    dataKey,
  });
}

// Files written under the other at-rest setting are invisible to the vault: never listed, read,
// or cleaned up. Starting anyway would silently strand them, so refuse and say why.
function assertOneAtRestMode(config: StatementsEngineConfig): void {
  const stray = (dir: string): string | null => {
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const path = join(dir, entry.name);
      if (entry.isDirectory()) {
        const found = stray(path);
        if (found) {
          return found;
        }
      } else if (entry.name.endsWith(NWENC_SUFFIX) !== config.encryptAtRest) {
        return path;
      }
    }
    return null;
  };

  for (const tenant of readdirSync(config.filestorePath, { withFileTypes: true })) {
    const vault = join(config.filestorePath, tenant.name, VAULT_DIR);
    if (!tenant.isDirectory() || !existsSync(vault)) {
      continue;
    }
    const found = stray(vault);
    if (found) {
      const mode = config.encryptAtRest ? "plaintext" : "encrypted";
      throw new Error(`statements.config.invalid.${mode}-files-in-filestore ${found}`);
    }
  }
}

export function ensureEngineDirectories(config: StatementsEngineConfig): void {
  mkdirSync(config.filestorePath, { recursive: true });
  assertOneAtRestMode(config);

  // Decrypted statements pass through this directory, and its path under the shared temp root
  // is predictable. Refuse one that another local user created or redirected with a symlink, and
  // keep it private to this process's user.
  const scratch = ephemeralPath();
  mkdirSync(scratch, { recursive: true, mode: 0o700 });
  const stat = lstatSync(scratch);
  const uid = process.getuid?.();
  if (!stat.isDirectory() || (uid !== undefined && stat.uid !== uid)) {
    throw new Error("statements.config.invalid.scratch-dir-not-owned");
  }
  chmodSync(scratch, 0o700);
}
