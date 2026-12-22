# ADR-007: Secrets Sealed on the Server

## Status

Accepted. [ADR-015](./015-end-to-end-encryption.md) replaces it for accounts with end-to-end encryption.

## Context

Account numbers, the passwords of statement files and the statement files themselves must not be readable in a database dump or backup. The Node app sealed some of them with a key per person that a server key opened, and others in the browser with a passphrase that the server never saw. Statement reading and matching need the plain values on the server, so the browser encryption had to be turned off for the features that people used most.

## Decision

- One server key (`SECRET_KEY`) seals these values with AES-256-GCM before they reach Postgres. The table, the column, the person and the row are authenticated with each value, so a value copied to another row does not open.
- Statement files live in Postgres, sealed, next to the statements they belong to.
- Transactions, categories and rules stay readable in the database, because the server searches and adds them up.
- Display names are sealed by RSAuth with its own key (`AUTH_ENCRYPTION_KEY`).

## Consequences

### Positive

- One database backup and one secret restore everything.
- A statement, its files and its transactions change together or not at all.

### Negative

- Whoever has both the database and the key reads everything. Keep the key out of the database backups.
- Losing `SECRET_KEY` loses account numbers, file passwords and statement files. There is no rotation yet.
- Statement files make the database larger. They are stored uncompressed and out of line, so the other queries do not read them.

## Alternatives Considered

| Alternative | Why rejected |
| --- | --- |
| End-to-end encryption for everyone | It needs an app on each device, and a lost key loses the books. It is a choice of each person (ADR-015) |
| A data key per person, sealed by the server key | The same server key opens all of them, so it protects nothing more |
| Files in a folder | A second place to back up, and no transaction spans it and the database |

## References

- [ADR-005: Authentication With rsauth](./005-authentication-with-rsauth.md)
- [Environment variables](../env.md)
