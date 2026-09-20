# ADR-003: End-to-End Encryption

## Status

Accepted

## Context

Sensitive application data must remain confidential even if a host operator can read the database, on-disk storage, or configuration. [ADR-002](002-authentication.md) covers authentication; this ADR defines the **client-side encryption boundary**.

Constraints:

- The server must never see plaintext of E2E fields or the data encryption key (DEK).
- Unlock once per browser; reuse the stored DEK for edits until sign-out.
- The secret that unlocks the vault is **not** the login password, because the server receives the login password at every sign-in and could otherwise derive the vault key.
- Changing or resetting the login password never touches the vault.
- Users may protect the same DEK with vault passphrase, recovery phrase, and/or passkey (WebAuthn PRF) slots; at least one slot is required for a vault.

## Decision

### Confidentiality Boundary

| Party | Role | Can decrypt E2E fields? |
| ----- | ---- | ----------------------- |
| Browser client | Holds session DEK; plaintext only in memory/UI | Yes, after unlock |
| Server | Stores opaque blobs and vault wraps | No |

Login identity, roles, MFA flags, and TOTP secrets (server-encrypted per ADR-004) are **not** E2E. Recovery email is stored as a **hash** for verification only.

### Key Hierarchy

```mermaid
flowchart TB
  subgraph browser [Browser — secrets never leave]
    SlotSecret[Slot secret]
    KEK[KEK per slot]
    DEK[DEK — 256-bit AES-GCM]
    Fields[Plaintext in memory / UI]

    SlotSecret -->|Argon2id or HKDF| KEK
    KEK -->|AES-GCM wrap| DEK
    DEK -->|AES-GCM seal| Fields
  end

  subgraph server [Server — stores only]
    Wraps[Vault wrap blobs]
    Opaque[Opaque field blobs]
  end

  DEK -.->|wrap only| Wraps
  Fields -.->|opaque ciphertext| Opaque
```

1. **DEK** — random 256-bit AES-GCM key, generated in the browser.
2. **KEK per vault slot** — derived from that slot's secret; wraps the DEK.
3. **Fields** — AES-GCM sealed with the DEK; stored as opaque text.

### Vault Slots

| Slot type | Secret source | Notes |
| --------- | ------------- | ----- |
| Passphrase | Vault passphrase chosen in the browser | Never sent to the server; at most one per user |
| Recovery phrase | BIP39 mnemonic | Plaintext never leaves the browser; multiple slots allowed; carries a verifier (below) |
| WebAuthn PRF | Passkey PRF output | One slot per credential |

Every slot type is optional; a vault exists when the user has at least one slot.

```mermaid
flowchart LR
  DEK[DEK]
  P[Password slot]
  R[Recovery phrase slots]
  W[WebAuthn PRF slots]

  P -->|wrap| DEK
  R -->|wrap| DEK
  W -->|wrap| DEK
```

### Auth vs Vault

```mermaid
flowchart TB
  subgraph auth [Authentication — ADR-002]
    Login[Password login]
    MFA[MFA TOTP WebAuthn]
    Session[Sessions and recovery email]
  end

  subgraph vault [Vault — this ADR]
    Slots[Vault slots]
    DEK[Data encryption key]
    Data[Sealed profile and account fields]
  end

  Login --> Session
  MFA --> Session
  Slots --> DEK
  DEK --> Data

  Reset[Password reset] --> auth
  Reset -.->|does not unlock| DEK
```

Password reset restores **authentication only**. Data recovery requires a surviving vault slot.

### Session Unlock

```mermaid
sequenceDiagram
  participant User
  participant Browser
  participant API
  participant DB

  User->>Browser: Login with password
  Browser->>API: Authenticate
  API-->>Browser: Session established
  User->>Browser: Enter vault passphrase (or phrase, or passkey)
  Browser->>Browser: Unwrap DEK from the matching slot
  Browser->>Browser: Store non-extractable DEK in IndexedDB
  Note over Browser: Browser unlocked until sign-out
  Browser->>API: Update profile or account field
  Note over Browser,API: Request body is opaque ciphertext only
  API->>DB: Persist opaque blob
```

While unlocked, API updates send opaque blobs when the user keeps E2E enabled for that field. Users may disable E2E per field in Profile → Encryption; the client may then send plaintext for that column. The server stores either form as opaque text with length checks only. Creating the first slot needs only a session. Adding, rotating, or deleting a slot afterwards requires the login password again, and a multifactor session when the account has multifactor, so a stolen session cannot lock the owner out.

### Key Storage in the Browser

The unlocked DEK is kept in IndexedDB as a **non-extractable** `CryptoKey`: page scripts can encrypt and decrypt with it but cannot read its bytes, which limits what an injected script can take. Wrapping the DEK into a new slot needs an extractable copy; that copy lives in memory only, in the tab that unlocked the vault, so after a reload the user unlocks again before adding a key. A strict Content-Security-Policy on whatever serves the web app is the main defense against script injection; `deploy/nginx.example.conf` shows one.

### Recovery Phrase Verifier

Argon2id over a slot secret yields 64 bytes: the first 32 are the key that wraps the DEK, the last 32 are a **verifier**. For recovery-phrase slots the server stores a SHA-256 hash of the verifier. It lets the server check that someone knows the phrase without being able to derive the wrapping key.

### Backup

Server backup copies vault wraps and sealed fields as opaque bytes. It never unwraps the DEK. Restore **replaces** destination vault rows with the archive slots. The DEK is recovered only if the user still knows a surviving slot secret (the vault passphrase or a recovery phrase). WebAuthn PRF slots are not portable onto a new account unless the same credential already exists there.

### Wire Format

Vault wraps and optional sealed fields use `{nonce_base64url}.{ciphertext_base64url}`. The server validates wrap shape for vault rows; tier-1 profile and account fields are stored as opaque text with length checks only.

### Advanced Recovery

When recovery email is enrolled and a recovery-phrase or passkey slot exists, the user completes advanced recovery: email token **plus** a proof the server can check (the recovery-phrase verifier, or an assertion from a passkey that has a vault slot) → MFA cleared and login password reset. The emailed link alone is never enough, and recovery does not change the vault. Plaintext recovery phrases in API bodies are rejected.

### Residuals

| Risk | Mitigation |
| ---- | ---------- |
| XSS while vault unlocked | Clear DEK on logout; CSP |
| Stolen session mutating slots | Per-slot proof requirements |
| Offline wrap guessing | Argon2id / BIP39 entropy |
| Lost all slot secrets | Permanent data loss (true E2EE trade-off) |

## Consequences

### Positive

- Sensitive data stays confidential against database and config access.
- Multiple unlock paths (password, phrase, passkey).

### Negative

- Lost all slot secrets means permanent data loss.
- Correct client crypto is mandatory; the server cannot recover plaintext.

## References

- [ADR-002](002-authentication.md) — authentication and recovery ceremonies
- [ADR-004](004-data-encryption-policy.md) — tier-1 classification
- [ADR-008](008-backup-archive.md) — vault wraps in backup ZIP
