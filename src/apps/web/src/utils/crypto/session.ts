import { exportDEK } from "@web/utils/crypto/aes";

const DB_NAME = "networthdb";
const STORE = "vault";
const DEK_ID = "dek";

/** The vault a key belongs to: its owner and the slots it could have been unlocked from. */
export type VaultOwner = { id: string; vaultSlots: { id: string }[] };

type Stored = { userId: string; slotIds: string[]; key: CryptoKey };

// What is persisted is a non-extractable CryptoKey: scripts can use it to encrypt and decrypt,
// but cannot read its bytes, so a script injected later cannot copy the key out of the browser.
let stored: Stored | null = null;
// Adding a decryption key means wrapping the DEK, which needs an extractable copy. It lives in
// memory only, for the tab that unlocked the vault; after a reload the user unlocks again.
let wrappable: CryptoKey | null = null;
// Bumped by every clear. Async work that started before a clear must not put a key back.
let generation = 0;
let pending: Promise<void> = Promise.resolve();

function store<T>(mode: IDBTransactionMode, run: (store: IDBObjectStore) => IDBRequest<T>) {
  return new Promise<T>((resolve, reject) => {
    const open = indexedDB.open(DB_NAME, 1);
    open.onupgradeneeded = () => open.result.createObjectStore(STORE);
    open.onerror = () => reject(open.error);
    open.onsuccess = () => {
      const db = open.result;
      const request = run(db.transaction(STORE, mode).objectStore(STORE));
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => reject(request.error);
      request.transaction?.addEventListener("complete", () => db.close());
    };
  });
}

// Private windows and blocked site data make IndexedDB throw; the vault then lasts for the tab.
function persist(run: () => Promise<unknown>): Promise<void> {
  if (typeof indexedDB === "undefined") {
    return pending;
  }
  pending = pending.then(run).then(
    () => undefined,
    () => undefined
  );
  return pending;
}

// A key is only good for the user who unlocked it, and only while their vault still has one of
// the slots it came from. A restored backup replaces every slot, which makes the old key stale.
function belongsTo(entry: Stored, owner: VaultOwner): boolean {
  return (
    entry.userId === owner.id && owner.vaultSlots.some((slot) => entry.slotIds.includes(slot.id))
  );
}

function slotIds(owner: VaultOwner): string[] {
  return owner.vaultSlots.map((slot) => slot.id);
}

/** Keep the unlocked DEK for this user until logout. `dek` must be extractable. */
export async function writeDEK(dek: CryptoKey, owner: VaultOwner): Promise<void> {
  const started = generation;
  const key = await crypto.subtle.importKey(
    "raw",
    (await exportDEK(dek)) as BufferSource,
    { name: "AES-GCM", length: 256 },
    false,
    ["encrypt", "decrypt"]
  );
  if (started !== generation) {
    return;
  }

  const entry: Stored = { userId: owner.id, slotIds: slotIds(owner), key };
  wrappable = dek;
  stored = entry;
  await persist(() => store("readwrite", (vault) => vault.put(entry, DEK_ID)));
}

/**
 * The DEK for `owner`, from memory or from this browser's storage. A key left behind by another
 * user, or made stale by a vault restore, is wiped instead of returned.
 */
export async function restoreDEK(owner: VaultOwner): Promise<CryptoKey | null> {
  await pending;
  const started = generation;

  let entry = stored;
  if (!entry && typeof indexedDB !== "undefined") {
    try {
      entry = (await store<Stored | undefined>("readonly", (vault) => vault.get(DEK_ID))) ?? null;
    } catch {
      entry = null;
    }
  }
  if (started !== generation) {
    return null;
  }
  if (!entry) {
    return null;
  }
  if (!belongsTo(entry, owner)) {
    await clearDEK();
    return null;
  }

  // Follow slot changes (a key added, the original removed) so the key stays recognised.
  const current = slotIds(owner);
  const changed = current.join() !== entry.slotIds.join();
  stored = { ...entry, slotIds: current };
  if (changed) {
    const next = stored;
    void persist(() => store("readwrite", (vault) => vault.put(next, DEK_ID)));
  }
  return entry.key;
}

/** The DEK for encrypting and decrypting fields, or null when the vault is locked. */
export async function readDEK(): Promise<CryptoKey | null> {
  await pending;
  return stored?.key ?? null;
}

/** The DEK in a form that can be wrapped into a new slot; null after a page reload. */
export function wrappableDEK(): CryptoKey | null {
  return wrappable;
}

export function clearDEK(): Promise<void> {
  generation += 1;
  stored = null;
  wrappable = null;
  return persist(() => store("readwrite", (vault) => vault.delete(DEK_ID)));
}
