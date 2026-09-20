import { useAuth } from "@web/contexts/Auth/Context";
import { useNotifications } from "@web/contexts/Notifications/Context";
import {
  recoveryPhraseLabel,
  resolvePasskeyName,
} from "@web/contexts/Settings/components/encryption/labels";
import {
  createVaultSlot,
  deleteVaultSlot,
  fetchMe,
  listWebAuthnCredentials,
  withSessionToken,
} from "@web/utils/api/routes/auth";
import type { WebAuthnCredential } from "@web/utils/api/routes/auth/mfa";
import type { VaultSlot } from "@web/utils/api/routes/auth/types";
import { randomBytes } from "@web/utils/crypto/aes";
import { wrappableDEK } from "@web/utils/crypto/session";
import {
  credentialIdsMatch,
  findPassphraseSlot,
  registerVaultPrf,
  wrapDEKForSlot,
} from "@web/utils/crypto/vault";
import { errorMessage } from "@web/utils/errors";
import { useCallback, useEffect, useMemo, useState } from "react";

const MAX_RECOVERY_PHRASES = 10;

export function useVault() {
  const { user, me, vaultStatus, applyMe } = useAuth();
  const { pushNotification } = useNotifications();

  const [passkeys, setPasskeys] = useState<WebAuthnCredential[]>([]);
  const [passkeysLoading, setPasskeysLoading] = useState(false);

  const [vaultModalOpen, setVaultModalOpen] = useState(false);
  // What to open once the vault is unlocked again (an add-key dialog).
  const [afterUnlock, setAfterUnlock] = useState<(() => void) | null>(null);

  const [removeSlot, setRemoveSlot] = useState<VaultSlot | null>(null);
  const [removeErrors, setRemoveErrors] = useState<string[]>([]);
  const [removeBusy, setRemoveBusy] = useState(false);

  const [recoveryOpen, setRecoveryOpen] = useState(false);
  const [recoveryErrors, setRecoveryErrors] = useState<string[]>([]);
  const [recoveryBusy, setRecoveryBusy] = useState(false);

  const [passkeyOpen, setPasskeyOpen] = useState(false);
  const [passkeyErrors, setPasskeyErrors] = useState<string[]>([]);
  const [passkeyBusy, setPasskeyBusy] = useState(false);

  const [passphraseOpen, setPassphraseOpen] = useState(false);
  const [passphraseErrors, setPassphraseErrors] = useState<string[]>([]);
  const [passphraseBusy, setPassphraseBusy] = useState(false);

  const slots = me?.vaultSlots ?? [];
  const vaultInitialized = Boolean(me?.vaultInitialized);
  const vaultUnlocked = vaultStatus === "unlocked";
  const manageDisabled = !vaultUnlocked;
  const showRemove = slots.length > 1;

  const passphraseSlot = findPassphraseSlot(slots);
  const recoverySlots = useMemo(
    () => slots.filter((slot) => slot.slotType === "recovery_phrase"),
    [slots]
  );
  const prfSlots = useMemo(() => slots.filter((slot) => slot.slotType === "webauthn_prf"), [slots]);

  const eligiblePasskeys = useMemo(
    () =>
      passkeys.filter(
        (passkey) =>
          !prfSlots.some((slot) => credentialIdsMatch(slot.credentialId, passkey.credentialId))
      ),
    [passkeys, prfSlots]
  );

  const recoveryIndexById = useMemo(() => {
    const map = new Map<string, number>();
    recoverySlots.forEach((slot, index) => {
      map.set(slot.id, index);
    });
    return map;
  }, [recoverySlots]);

  const loadPasskeys = useCallback(async () => {
    setPasskeysLoading(true);
    try {
      const response = await withSessionToken((sessionToken) =>
        listWebAuthnCredentials(sessionToken)
      );
      setPasskeys(response.items);
    } catch {
      setPasskeys([]);
    } finally {
      setPasskeysLoading(false);
    }
  }, []);

  // Listed whether or not multifactor is on (a registered key must never be invisible), and
  // reloaded whenever the account's sign-in factors change.
  const factors = user?.multifactorMethods.join(",");
  useEffect(() => {
    if (factors !== undefined) {
      void loadPasskeys();
    }
  }, [factors, loadPasskeys]);

  async function refreshMe(): Promise<void> {
    await withSessionToken(async (sessionToken) => {
      await applyMe(await fetchMe(sessionToken));
    });
  }

  // The server says which check failed (password or second factor); show its words.
  function vaultAuthError(error: unknown): string[] {
    return [errorMessage(error, "Could not update decryption keys.")];
  }

  // Wrapping the DEK into a new slot needs its extractable copy, which exists only in the tab that
  // unlocked the vault. After a reload, ask for the passphrase again instead of failing.
  // Adding a key needs the vault unlocked in this tab, so ask for that before the add dialog
  // opens rather than failing inside it.
  function whenUnlocked(open: () => void): void {
    if (wrappableDEK()) {
      open();
      return;
    }
    setAfterUnlock(() => open);
    setVaultModalOpen(true);
  }

  // Closing the unlock dialog without unlocking drops whatever was waiting on it.
  function closeUnlock(unlocked: boolean): void {
    setVaultModalOpen(false);
    if (unlocked) {
      afterUnlock?.();
    }
    setAfterUnlock(null);
  }

  function requireWrappable(): CryptoKey {
    const dek = wrappableDEK();
    if (!dek) {
      setVaultModalOpen(true);
      throw new Error("Unlock your vault again, then add the key.");
    }
    return dek;
  }

  async function handleRemoveConfirm(password: string) {
    if (!removeSlot) {
      return;
    }
    setRemoveBusy(true);
    setRemoveErrors([]);
    try {
      await withSessionToken((sessionToken) =>
        deleteVaultSlot(sessionToken, removeSlot.id, { password })
      );
      await refreshMe();
      setRemoveSlot(null);
      pushNotification("Decryption key removed.", "success");
    } catch (error) {
      setRemoveErrors(vaultAuthError(error));
    } finally {
      setRemoveBusy(false);
    }
  }

  async function handleRecoveryConfirm(phrase: string, label: string, password: string) {
    setRecoveryBusy(true);
    setRecoveryErrors([]);
    try {
      const dek = requireWrappable();
      const slot = await wrapDEKForSlot(dek, "recovery_phrase", phrase);
      await withSessionToken((sessionToken) =>
        createVaultSlot(sessionToken, {
          slotType: "recovery_phrase",
          ...slot,
          label: label || undefined,
          password,
        })
      );
      await refreshMe();
      setRecoveryOpen(false);
      pushNotification("Decryption key added.", "success");
    } catch (error) {
      setRecoveryErrors(vaultAuthError(error));
    } finally {
      setRecoveryBusy(false);
    }
  }

  async function handlePasskeyConfirm(
    passkey: WebAuthnCredential,
    label: string,
    password: string
  ) {
    setPasskeyBusy(true);
    setPasskeyErrors([]);
    try {
      const dek = requireWrappable();
      const prfSalt = randomBytes(16);
      const prfOutput = await registerVaultPrf(passkey.credentialId, prfSalt);
      const wrapped = await wrapDEKForSlot(dek, "webauthn_prf", prfOutput, prfSalt);
      await withSessionToken((sessionToken) =>
        createVaultSlot(sessionToken, {
          slotType: "webauthn_prf",
          salt: wrapped.salt,
          wrapBlob: wrapped.wrapBlob,
          credentialId: passkey.credentialId,
          label,
          password,
        })
      );
      await refreshMe();
      setPasskeyOpen(false);
      pushNotification("Decryption key added.", "success");
    } catch (error) {
      setPasskeyErrors(vaultAuthError(error));
    } finally {
      setPasskeyBusy(false);
    }
  }

  async function handlePassphraseConfirm(passphrase: string, password: string) {
    setPassphraseBusy(true);
    setPassphraseErrors([]);
    try {
      const dek = requireWrappable();
      const { salt, wrapBlob } = await wrapDEKForSlot(dek, "passphrase", passphrase);
      await withSessionToken((sessionToken) =>
        createVaultSlot(sessionToken, { slotType: "passphrase", salt, wrapBlob, password })
      );
      await refreshMe();
      setPassphraseOpen(false);
      pushNotification("Decryption key added.", "success");
    } catch (error) {
      setPassphraseErrors(vaultAuthError(error));
    } finally {
      setPassphraseBusy(false);
    }
  }

  const removeSlotLabel = removeSlot
    ? removeSlot.slotType === "recovery_phrase"
      ? recoveryPhraseLabel(removeSlot, recoveryIndexById.get(removeSlot.id) ?? 0)
      : removeSlot.slotType === "webauthn_prf"
        ? resolvePasskeyName(removeSlot, passkeys)
        : "Vault passphrase"
    : "";

  const canAddPassphrase = passphraseSlot === undefined;
  const canAddRecoveryPhrase = recoverySlots.length < MAX_RECOVERY_PHRASES;
  const canLinkPasskey = !passkeysLoading && eligiblePasskeys.length > 0;

  return {
    user,
    me,
    slots,
    passkeys,
    passkeysLoading,
    vaultInitialized,
    vaultUnlocked,
    manageDisabled,
    showRemove,
    prfSlots,
    eligiblePasskeys,
    recoveryIndexById,
    removeSlotLabel,
    canAddPassphrase,
    canAddRecoveryPhrase,
    canLinkPasskey,
    vaultModalOpen,
    setVaultModalOpen,
    whenUnlocked,
    closeUnlock,
    removeSlot,
    setRemoveSlot,
    removeErrors,
    setRemoveErrors,
    removeBusy,
    handleRemoveConfirm,
    recoveryOpen,
    setRecoveryOpen,
    recoveryErrors,
    setRecoveryErrors,
    recoveryBusy,
    handleRecoveryConfirm,
    passkeyOpen,
    setPasskeyOpen,
    passkeyErrors,
    setPasskeyErrors,
    passkeyBusy,
    handlePasskeyConfirm,
    passphraseOpen,
    setPassphraseOpen,
    passphraseErrors,
    setPassphraseErrors,
    passphraseBusy,
    handlePassphraseConfirm,
  };
}
