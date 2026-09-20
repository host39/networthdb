export { openField, sealField } from "@web/utils/crypto/vault/fields";
export {
  credentialIdsMatch,
  findPassphraseSlot,
  generateRecoveryPhrase,
  phraseVerifier,
  validatePassphrase,
  wrapDEKForSlot,
} from "@web/utils/crypto/vault/slots";
export type {
  AutoUnlockResult,
  UnlockContext,
  UnlockMethod,
  WebAuthnUnlockContext,
} from "@web/utils/crypto/vault/types";
export {
  listUnlockMethods,
  setupVault,
  tryAutoUnlock,
  unlockVaultManual,
} from "@web/utils/crypto/vault/unlock";
export {
  authenticateVaultPrf,
  buildPrfAuthenticationExtensions,
  extractWebAuthnUnlockContext,
  registerVaultPrf,
} from "@web/utils/crypto/vault/webauth";
