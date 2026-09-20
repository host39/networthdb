import { AUTH_ACR_AAL2 } from "@core/domains/auth/helpers";
import type { WebAuthnCredentialRepository } from "@core/domains/auth/repositories/webauthn-credential-repository";
import { DisplayName } from "@core/domains/user/entities/user/display-name";
import type { User } from "@core/domains/user/entities/user/index";
import type { UserRepository } from "@core/domains/user/repositories/user-repository";
import {
  isVaultSlotType,
  MAX_RECOVERY_PHRASE_SLOTS,
  VAULT_SLOT_TYPE_PASSPHRASE,
  VAULT_SLOT_TYPE_RECOVERY_PHRASE,
  VAULT_SLOT_TYPE_WEBAUTHN_PRF,
  VAULT_VERIFIER_PATTERN,
  type VaultSlotType,
} from "@core/domains/user/vault/constants";
import { VaultSlot } from "@core/domains/user/vault/entities/vault-slot";
import type { VaultSlotRepository } from "@core/domains/user/vault/repositories/vault-slot-repository";
import type {
  VaultPublicState,
  VaultSlotInput,
  VaultSlotPublic,
  VaultSlotUpdateInput,
} from "@core/domains/user/vault/types";
import type { PasswordHasher, TokenDigest } from "@core/ports/auth";
import {
  BusinessRuleError,
  ConflictError,
  EntityNotFoundError,
  UnauthorizedError,
  ValidationError,
} from "@core/shared/errors/domain-error";
import { findFirst } from "@core/shared/query";

const SHA256_HEX_PATTERN = /^[0-9a-f]{64}$/;

function toPublicSlot(slot: VaultSlot): VaultSlotPublic {
  return {
    id: slot.id,
    slotType: slot.slotType,
    salt: slot.salt,
    wrapBlob: slot.wrapBlob,
    credentialId: slot.credentialId ? VaultSlot.encodeCredentialId(slot.credentialId) : null,
    label: slot.label,
  };
}

export class VaultService {
  constructor(
    private readonly users: UserRepository,
    private readonly vaultSlots: VaultSlotRepository,
    private readonly webauthnCredentials: WebAuthnCredentialRepository,
    private readonly password: PasswordHasher,
    private readonly tokens: TokenDigest
  ) {}

  async get(userId: string): Promise<VaultPublicState> {
    const user = await this._get(userId);
    const slots = await this.vaultSlots.findByFilters({ userId: user.id });

    return {
      vaultInitialized: slots.length > 0,
      vaultSlots: slots.map(toPublicSlot),
      displayName: user.displayName?.toString() ?? null,
    };
  }

  async initialize(
    userId: string,
    authAcr: string,
    slots: VaultSlotInput[],
    displayName?: string | null
  ): Promise<VaultSlotPublic[]> {
    const user = await this._get(userId);

    if (slots.length === 0) {
      throw new ValidationError("At least one vault slot is required.");
    }

    const existingCount = await this.vaultSlots.aggregate({ userId: user.id });
    if (existingCount > 0) {
      throw new ConflictError("Vault is already initialized.");
    }

    const name = DisplayName.parseOptional(displayName);

    const existing: VaultSlot[] = [];
    const pending: VaultSlot[] = [];
    const now = new Date();

    // Nothing is encrypted yet, so a session is enough; later changes also need the password.
    this._assertAal(user, authAcr);

    for (const input of slots) {
      const slot = await this._validateSlotInput(user.id, input, existing, now);
      pending.push(slot);
      existing.push(slot);
    }

    const created = await this.vaultSlots.create(pending);
    const createdSlots = Array.isArray(created) ? created : [created];
    if (name !== null) {
      await this.users.save(user.withDisplayName(name));
    }

    return createdSlots.map(toPublicSlot);
  }

  async create(userId: string, authAcr: string, input: VaultSlotInput): Promise<VaultSlotPublic> {
    const user = await this._get(userId);
    const existing = await this.vaultSlots.findByFilters({ userId: user.id });

    if (existing.length === 0) {
      throw new BusinessRuleError(
        "Initialize the vault before adding a key.",
        "VAULT_NOT_INITIALIZED"
      );
    }

    await this._authorize(user, authAcr, input.password);
    const slot = await this._validateSlotInput(user.id, input, existing, new Date());
    const created = await this.vaultSlots.create(slot);
    const createdSlot = Array.isArray(created) ? created[0] : created;
    if (!createdSlot) {
      throw new ValidationError("Vault slot could not be created.");
    }

    return toPublicSlot(createdSlot);
  }

  async rotateWrap(
    userId: string,
    authAcr: string,
    slotId: string,
    input: VaultSlotUpdateInput
  ): Promise<VaultSlotPublic> {
    const user = await this._get(userId);
    const slot = await this._getOwnedSlot(user.id, slotId);
    if (slot.slotType === VAULT_SLOT_TYPE_RECOVERY_PHRASE) {
      // A phrase cannot change, so there is nothing to re-wrap; replace the slot instead.
      throw new ValidationError("Recovery phrase slots cannot be rotated.");
    }

    await this._authorize(user, authAcr, input.password);

    const updatedAt = new Date();
    const updated = slot.withWrap(input.salt, input.wrapBlob, updatedAt);

    const [saved] = await this.vaultSlots.update(
      { id: slot.id },
      {
        salt: updated.salt,
        wrapBlob: updated.wrapBlob,
        updatedAt,
      }
    );
    if (!saved) {
      throw new EntityNotFoundError("VaultSlot", slot.id);
    }

    return toPublicSlot(saved);
  }

  async restoreSlots(
    userId: string,
    slots: Array<{
      slotType: string;
      salt: string;
      wrapBlob: string;
      label?: string | null;
      credentialId?: string | null;
      verifierHash?: string | null;
    }>
  ): Promise<{ imported: number; skippedPrf: number }> {
    await this._get(userId);
    const now = new Date();
    const pending: VaultSlot[] = [];
    let skippedPrf = 0;

    for (const input of slots) {
      if (input.slotType === VAULT_SLOT_TYPE_WEBAUTHN_PRF) {
        const prf = await this.tryImportPrfSlot(userId, input, pending, now);
        if (prf.skipped) {
          skippedPrf += 1;
        }
        continue;
      }
      const slot = await this.importStandardBackupSlot(userId, input, pending, now);
      pending.push(slot);
    }

    if (pending.length === 0) {
      throw new ValidationError("Backup has no usable vault slots.");
    }

    await this.vaultSlots.replace(userId, pending);
    return { imported: pending.length, skippedPrf };
  }

  private async tryImportPrfSlot(
    userId: string,
    input: {
      salt: string;
      wrapBlob: string;
      label?: string | null;
      credentialId?: string | null;
    },
    pending: VaultSlot[],
    now: Date
  ): Promise<{ skipped: boolean }> {
    try {
      const slot = await this._validateSlotInput(
        userId,
        {
          slotType: VAULT_SLOT_TYPE_WEBAUTHN_PRF,
          salt: input.salt,
          wrapBlob: input.wrapBlob,
          label: input.label ?? undefined,
          credentialId: input.credentialId ?? undefined,
        },
        pending,
        now
      );
      pending.push(slot);
      return { skipped: false };
    } catch (error) {
      if (error instanceof ValidationError || error instanceof ConflictError) {
        return { skipped: true };
      }
      throw error;
    }
  }

  private async importStandardBackupSlot(
    userId: string,
    input: {
      slotType: string;
      salt: string;
      wrapBlob: string;
      label?: string | null;
      credentialId?: string | null;
      verifierHash?: string | null;
    },
    pending: VaultSlot[],
    now: Date
  ): Promise<VaultSlot> {
    // Same limits as adding a slot, checked first so a bad backup gets a message about itself.
    const sameType = pending.filter((slot) => slot.slotType === input.slotType).length;
    if (input.slotType === VAULT_SLOT_TYPE_PASSPHRASE && sameType > 0) {
      throw new ValidationError("Backup contains duplicate passphrase slots.");
    }
    if (
      input.slotType === VAULT_SLOT_TYPE_RECOVERY_PHRASE &&
      sameType >= MAX_RECOVERY_PHRASE_SLOTS
    ) {
      throw new ValidationError("Backup has too many recovery phrase slots.");
    }
    if (!isVaultSlotType(input.slotType)) {
      throw new ValidationError("Vault slot type is invalid.");
    }
    return this._validateSlotInput(
      userId,
      {
        slotType: input.slotType,
        salt: input.salt,
        wrapBlob: input.wrapBlob,
        label: input.label ?? undefined,
        credentialId: input.credentialId ?? undefined,
      },
      pending,
      now,
      input.verifierHash ?? null
    );
  }

  async delete(userId: string, authAcr: string, slotId: string, password?: string): Promise<void> {
    const user = await this._get(userId);
    const existing = await this.vaultSlots.findByFilters({ userId: user.id });

    if (existing.length <= 1) {
      throw new BusinessRuleError("At least one decryption key is required.", "VAULT_LAST_SLOT");
    }

    const slot = await this._getOwnedSlot(user.id, slotId);
    await this._authorize(user, authAcr, password);
    if (!(await this.vaultSlots.deleteUnlessLast(user.id, slot.id))) {
      throw new BusinessRuleError("At least one decryption key is required.", "VAULT_LAST_SLOT");
    }
  }

  async canDeleteCredential(userId: string, credentialId: Buffer): Promise<boolean> {
    const slot = await findFirst(this.vaultSlots.findByFilters.bind(this.vaultSlots), {
      userId,
      credentialId,
    });
    if (!slot) {
      return false;
    }

    const count = await this.vaultSlots.aggregate({ userId });
    if (count <= 1) {
      throw new BusinessRuleError("At least one decryption key is required.", "VAULT_LAST_KEY");
    }

    return true;
  }

  async deleteCredential(userId: string, credentialId: Buffer): Promise<void> {
    await this.vaultSlots.delete({ userId, credentialId });
  }

  async list(userId: string): Promise<VaultSlot[]> {
    return this.vaultSlots.findByFilters({ userId });
  }

  /**
   * Ways the owner can prove themselves in advanced recovery. A passkey slot counts only while
   * its passkey is still registered: without the passkey the server has nothing to verify.
   */
  async recoveryMethods(userId: string): Promise<VaultSlotType[]> {
    const [slots, credentials] = await Promise.all([
      this.vaultSlots.findByFilters({ userId }),
      this.webauthnCredentials.findByFilters({ userId }),
    ]);
    const methods: VaultSlotType[] = [];
    if (slots.some((slot) => slot.slotType === VAULT_SLOT_TYPE_RECOVERY_PHRASE)) {
      methods.push(VAULT_SLOT_TYPE_RECOVERY_PHRASE);
    }
    if (this.filterPrf(slots, credentials).length > 0) {
      methods.push(VAULT_SLOT_TYPE_WEBAUTHN_PRF);
    }
    return methods;
  }

  /** Removes passkey slots whose passkey is no longer registered; nothing could open them. */
  async pruneSlots(userId: string): Promise<void> {
    const [slots, credentials] = await Promise.all([
      this.vaultSlots.findByFilters({ userId, slotType: VAULT_SLOT_TYPE_WEBAUTHN_PRF }),
      this.webauthnCredentials.findByFilters({ userId }),
    ]);
    const live = new Set(credentials.map((credential) => credential.credentialId.toString("hex")));
    for (const slot of slots) {
      if (slot.credentialId === null || !live.has(slot.credentialId.toString("hex"))) {
        await this.vaultSlots.delete({ id: slot.id, userId });
      }
    }
  }

  /** True when `verifier` was derived from the phrase behind one of the user's phrase slots. */
  async verifyPhrase(userId: string, verifier: string): Promise<boolean> {
    if (!VAULT_VERIFIER_PATTERN.test(verifier)) {
      return false;
    }

    const hash = this.tokens.sha256Hex(verifier);
    const slots = await this.vaultSlots.findByFilters({
      userId,
      slotType: VAULT_SLOT_TYPE_RECOVERY_PHRASE,
    });
    return slots.some((slot) => slot.verifierHash === hash);
  }

  filterPrf<T extends { credentialId: Buffer }>(
    slots: readonly { slotType: string; credentialId: Buffer | null }[],
    credentials: T[]
  ): T[] {
    const prfIds = new Set<string>();
    for (const slot of slots) {
      if (slot.slotType === VAULT_SLOT_TYPE_WEBAUTHN_PRF && slot.credentialId !== null) {
        prfIds.add(slot.credentialId.toString("hex"));
      }
    }

    return credentials.filter((credential) => prfIds.has(credential.credentialId.toString("hex")));
  }

  matchesPrfCredential(
    slots: readonly { slotType: string; credentialId: Buffer | null }[],
    credentialId: Buffer
  ): boolean {
    return slots.some(
      (slot) =>
        slot.slotType === VAULT_SLOT_TYPE_WEBAUTHN_PRF &&
        slot.credentialId !== null &&
        slot.credentialId.equals(credentialId)
    );
  }

  private async _validateSlotInput(
    userId: string,
    input: VaultSlotInput,
    existing: VaultSlot[],
    now: Date,
    importedVerifierHash: string | null = null
  ): Promise<VaultSlot> {
    const slotType = input.slotType.trim();
    let credentialId: Buffer | null = null;
    let verifierHash: string | null = null;

    switch (slotType) {
      case VAULT_SLOT_TYPE_PASSPHRASE:
        if (existing.some((slot) => slot.slotType === VAULT_SLOT_TYPE_PASSPHRASE)) {
          throw new ConflictError("That vault slot already exists.");
        }
        break;
      case VAULT_SLOT_TYPE_RECOVERY_PHRASE: {
        const count = existing.filter(
          (slot) => slot.slotType === VAULT_SLOT_TYPE_RECOVERY_PHRASE
        ).length;
        if (count >= MAX_RECOVERY_PHRASE_SLOTS) {
          throw new ConflictError("That vault slot already exists.");
        }
        verifierHash = this._verifierHash(input.verifier, importedVerifierHash);
        break;
      }
      case VAULT_SLOT_TYPE_WEBAUTHN_PRF: {
        if (!input.credentialId || input.credentialId.trim().length === 0) {
          throw new ValidationError("Credential id is required.", { field: "credentialId" });
        }

        const raw = VaultSlot.parseCredentialId(input.credentialId);
        const credential = await findFirst(
          this.webauthnCredentials.findByFilters.bind(this.webauthnCredentials),
          { credentialId: raw }
        );
        if (!credential || credential.userId !== userId) {
          throw new ValidationError("Credential was not found.", { field: "credentialId" });
        }

        if (
          existing.some(
            (slot) =>
              slot.slotType === VAULT_SLOT_TYPE_WEBAUTHN_PRF &&
              slot.credentialId !== null &&
              slot.credentialId.equals(raw)
          )
        ) {
          throw new ConflictError("That vault slot already exists.");
        }

        credentialId = raw;
        break;
      }
    }

    return VaultSlot.create({
      userId,
      slotType: input.slotType,
      salt: input.salt,
      wrapBlob: input.wrapBlob,
      label: input.label,
      credentialId,
      verifierHash,
      createdAt: now,
      updatedAt: now,
    });
  }

  // A backup already holds the hash; a new slot sends the verifier itself.
  private _verifierHash(verifier: string | undefined, importedHash: string | null): string {
    if (importedHash && SHA256_HEX_PATTERN.test(importedHash)) {
      return importedHash;
    }
    if (!verifier || !VAULT_VERIFIER_PATTERN.test(verifier)) {
      throw new ValidationError("Recovery phrase verifier is invalid.", { field: "verifier" });
    }

    return this.tokens.sha256Hex(verifier);
  }

  /** Proves the caller may replace this user's vault keys. Call before `restoreSlots`. */
  async authorize(userId: string, authAcr: string, password?: string): Promise<void> {
    await this._authorize(await this._get(userId), authAcr, password);
  }

  private _assertAal(user: User, authAcr: string): void {
    if (user.multifactorEnabled && authAcr !== AUTH_ACR_AAL2) {
      throw new UnauthorizedError(
        "Sign out and sign in again with your second factor to change encryption keys."
      );
    }
  }

  // Changing or removing a key can lock the owner out of their data, so a stolen session alone
  // must not be enough: every change re-checks the login password.
  private async _authorize(user: User, authAcr: string, password?: string): Promise<void> {
    this._assertAal(user, authAcr);
    if (!password || !(await this.password.verify(password, user.passwordHash))) {
      throw new UnauthorizedError("Your login password is incorrect.");
    }
  }

  private async _get(userId: string): Promise<User> {
    const user = await this.users.findById(userId);
    if (!user) {
      throw new UnauthorizedError("Session is invalid or expired.");
    }

    return user;
  }

  private async _getOwnedSlot(userId: string, slotId: string): Promise<VaultSlot> {
    const slot = await this.vaultSlots.findById(slotId);
    if (!slot || slot.userId !== userId) {
      throw new EntityNotFoundError("VaultSlot", slotId);
    }

    return slot;
  }
}
