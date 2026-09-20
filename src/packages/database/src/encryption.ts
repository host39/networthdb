import { randomBytes } from "node:crypto";
import { parseStorageEnv } from "@database/env";
import { users } from "@database/schema/users/index";
import type { DbClient } from "@database/types";
import { EntityNotFoundError } from "@ndb/core";
import { decrypt as decryptBlob, encrypt as encryptBlob, isEncrypted } from "@ndb/encryption";
import { and, eq, isNull } from "drizzle-orm";

const DATA_KEY_LEN = 32;

export class Cryptography {
  constructor(private readonly storage = parseStorageEnv()) {}

  private _getKey(): Buffer {
    const { encryption } = this.storage;
    if (!encryption.key) {
      throw new Error("database.storage.blob.invalid.master-key-required");
    }

    return encryption.key;
  }

  private async _getUser(db: DbClient, userId: string) {
    const rows = await db.select().from(users).where(eq(users.id, userId)).limit(1);
    const row = rows[0];
    if (!row) {
      throw new EntityNotFoundError("User", userId);
    }

    return row;
  }

  async encrypt(db: DbClient, userId: string, plaintext: Buffer): Promise<Buffer> {
    const { encryption } = this.storage;
    if (!encryption.enabled) {
      return plaintext;
    }

    const dataKey = await this.ensureDataKey(db, userId);
    return encryptBlob(dataKey, plaintext);
  }

  async decrypt(db: DbClient, userId: string, blob: Buffer): Promise<Buffer> {
    const { encryption } = this.storage;
    if (!encryption.enabled) {
      return blob;
    }

    if (!isEncrypted(blob)) {
      throw new Error("database.storage.blob.invalid.not-encrypted");
    }

    const dataKey = await this.loadDataKey(db, userId);
    return decryptBlob(dataKey, blob);
  }

  async loadDataKey(db: DbClient, userId: string): Promise<Buffer> {
    const masterKey = this._getKey();
    const row = await this._getUser(db, userId);
    if (!row.encryptionSecret) {
      throw new Error("database.storage.user-data-key.not-initialized");
    }

    return decryptBlob(masterKey, row.encryptionSecret);
  }

  async ensureDataKey(db: DbClient, userId: string): Promise<Buffer> {
    const masterKey = this._getKey();
    const row = await this._getUser(db, userId);
    if (row.encryptionSecret) {
      return decryptBlob(masterKey, row.encryptionSecret);
    }

    // Two concurrent first writes must agree on one key, or blobs sealed with the loser are lost.
    const dataKey = randomBytes(DATA_KEY_LEN);
    const claimed = await db
      .update(users)
      .set({ encryptionSecret: encryptBlob(masterKey, dataKey) })
      .where(and(eq(users.id, userId), isNull(users.encryptionSecret)))
      .returning({ id: users.id });

    return claimed.length > 0 ? dataKey : this.loadDataKey(db, userId);
  }
}

export function createCryptography(storage = parseStorageEnv()): Cryptography {
  return new Cryptography(storage);
}

export const cryptography = createCryptography();
