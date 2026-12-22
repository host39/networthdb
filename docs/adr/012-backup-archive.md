# ADR-012: Backup Archive

## Status

Accepted

## Context

People need a copy of their books that they keep themselves: to move to another server, to undo a mistake, or to leave. A database dump holds the data of everybody and needs the server's keys.

## Decision

- A backup is one ZIP archive with AES-256 under a password of at least 12 characters. Common archive programs open it, so the statement files stay readable without this app.
- It holds `manifest.json`, `books.json` and the statement files. `books.json` has the accounts with their secrets, categories, tags, rules, transactions, statements and client settings, read as of one moment.
- Mail sources are left out. The API never returns their passwords, and a backup under a password of the caller's choice would.
- An export is written while it is sent. Nothing is stored on the server.
- A restore replaces every record of the person in one database transaction. When anything fails, nothing has changed. It is refused while the person has records, unless the request says `replace`.
- Records keep their ids. A backup therefore cannot be restored into a second account while the first one is on the same server.
- The manifest names the format. Another format is refused, and until 1.0.0 no older one is read.

## Consequences

### Positive

- After a restore the balances are those of the backup, because they are [computed from its transactions](./006-ledger-without-summaries.md).
- There is no backup folder to protect, to expire or to clean up.

### Negative

- ZIP derives its key with only 1,000 rounds of PBKDF2, so a guessable password falls quickly. Use a long random one.
- An archive is in memory while it is restored. Only one restore runs at a time, up to 512 MiB.
- An export that fails halfway shows as a download that breaks off.

## Alternatives Considered

| Alternative | Why rejected |
| --- | --- |
| Merging a backup into the records | Two histories of the same account cannot be told apart from duplicates |
| A background job with a finished file on the server | A second copy of everything private, for a download that takes seconds |
| age encryption | A better key derivation, but few people have a program that opens it |

## References

- [ADR-007: Secrets Sealed on the Server](./007-secrets-sealed-on-the-server.md)
- [ADR-011: Statements From Mail](./011-statements-from-mail.md)
