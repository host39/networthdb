import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { dirname, join, resolve, sep } from "node:path";
import { decrypt, encrypt, isEncrypted } from "@ndb/encryption";

export const NWENC_SUFFIX = ".nwenc";
export const VAULT_DIR = ".vault";

type FileStoreConfig = {
  tenantRoot: string;
  encryptAtRest: boolean;
  dataKey: Buffer | null;
};

function toPosixRelative(relative: string): string {
  return relative.replaceAll("\\", "/");
}

function isFile(path: string): boolean {
  return existsSync(path) && statSync(path).isFile();
}

export class VaultStore {
  private readonly vaultRoot: string;

  constructor(private readonly config: FileStoreConfig) {
    this.vaultRoot = resolve(config.tenantRoot, VAULT_DIR);
  }

  writeBytes(relative: string, data: Buffer): void {
    const key = toPosixRelative(relative);
    const target = this.storedPath(key);
    this.ensureParent(target);
    writeFileSync(target, this.config.encryptAtRest ? encrypt(this.dataKey(), data) : data);
  }

  readBytes(relative: string): Buffer | null {
    const key = toPosixRelative(relative);
    if (!this.config.encryptAtRest) {
      const plain = this.plaintextPath(key);
      return isFile(plain) ? readFileSync(plain) : null;
    }

    const enc = this.encryptedPath(key);
    if (!isFile(enc)) {
      return null;
    }

    const blob = readFileSync(enc);
    if (!isEncrypted(blob)) {
      throw new Error("statements.store.invalid.blob-not-encrypted");
    }

    return decrypt(this.dataKey(), blob);
  }

  exists(relative: string): boolean {
    return isFile(this.storedPath(toPosixRelative(relative)));
  }

  // Removes the file in either form. A delete must never leave a readable copy behind, even one
  // written under a different at-rest setting.
  unlink(relative: string): void {
    const key = toPosixRelative(relative);
    for (const target of [this.plaintextPath(key), this.encryptedPath(key)]) {
      if (isFile(target)) {
        rmSync(target);
      }
    }
  }

  list(prefix?: string): string[] {
    if (!existsSync(this.vaultRoot) || !statSync(this.vaultRoot).isDirectory()) {
      return [];
    }

    const normalizedPrefix = prefix ? toPosixRelative(prefix) : undefined;
    const keys = new Set<string>();
    this.collectKeys(this.vaultRoot, normalizedPrefix, keys);
    return [...keys].sort();
  }

  private dataKey(): Buffer {
    if (!this.config.dataKey) {
      throw new Error("statements.store.invalid.key-required");
    }

    return this.config.dataKey;
  }

  private storedPath(relative: string): string {
    return this.config.encryptAtRest ? this.encryptedPath(relative) : this.plaintextPath(relative);
  }

  private plaintextPath(relative: string): string {
    const target = resolve(this.vaultRoot, relative);
    if (!target.startsWith(this.vaultRoot + sep)) {
      throw new Error("statements.store.invalid.path-outside-vault");
    }

    return target;
  }

  private encryptedPath(relative: string): string {
    return `${this.plaintextPath(relative)}${NWENC_SUFFIX}`;
  }

  private ensureParent(target: string): void {
    mkdirSync(dirname(target), { recursive: true });
  }

  private collectKeys(current: string, prefix: string | undefined, keys: Set<string>): void {
    for (const entry of readdirSync(current, { withFileTypes: true })) {
      const path = join(current, entry.name);
      if (entry.isDirectory()) {
        this.collectKeys(path, prefix, keys);
        continue;
      }
      if (!entry.isFile()) {
        continue;
      }

      // Only files in the active at-rest mode are part of the vault.
      if (entry.name.endsWith(NWENC_SUFFIX) !== this.config.encryptAtRest) {
        continue;
      }

      const stored = toPosixRelative(path.slice(this.vaultRoot.length + 1));
      const relative = this.config.encryptAtRest ? stored.slice(0, -NWENC_SUFFIX.length) : stored;
      if (prefix && !relative.startsWith(prefix)) {
        continue;
      }
      keys.add(relative);
    }
  }
}
