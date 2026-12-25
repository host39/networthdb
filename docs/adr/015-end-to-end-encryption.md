# ADR-015: End-to-End Encryption

## Status

Accepted. For accounts that turn it on, it replaces the decision of [ADR-007](./007-secrets-sealed-on-the-server.md).

## Context

ADR-007 protects a stolen database, but not against whoever runs the server or has its key. A person should be able to keep their books from both. The server then can neither search nor add up, and people have up to two million transactions. The [Linux and Android apps](./014-linux-and-android-apps.md) can hold the books on the device.

## Decision

- Encryption is a switch for the whole account, off by default. The operator cannot take the choice away: a server without the vault could not tell who is encrypted.
- All cryptography is [RSAuth's](https://github.com/atb00ker/rsauth/blob/main/docs/adr/023-shared-record-encryption.md): one random key per account, records and files sealed with it, and one wrapped copy of the key for each way to unlock.
- A recovery key is required. The sign-in password and a passphrase can be added.
- The server keeps the id, kind, version, size and time of a record, and the id of its key. Everything else is sealed: accounts, transactions, categories, tags, rules, statements with their files, mail sources with their passwords, and settings. The id, the kind and the account are authenticated with the content, so a record does not open in another place.
- The apps keep the books in a SQLCipher database and run the routes and services of the server over it. Statements, mails, rules, balances, search and backups work there.
- The key of the account stays in the secret store of the system (Secret Service on Linux, Keystore on Android). Without a store, the person unlocks the account at every start.
- The web app shows an encrypted account a page that links to the apps.
- The server refuses plaintext for an encrypted account on every route, access tokens included.
- Turning on and off runs in phases, with one complete copy of the books at every moment ([sync](../sync.md)). Any device can take over what another one left unfinished.
- An AI client reaches the books through a Unix socket in the Linux app's private directory, with a token of its own ([MCP server](../mcp.md#encrypted-accounts)).

## A Server That Lies

A review looked at a server that was taken over, alone or together with whoever has a replaced key. All findings are fixed and have a test in `apps/api/src/routes/tests_device.rs`.

| Finding | Severity | Now |
| --- | --- | --- |
| The server refused the session, and the app sent it the request in plaintext | High | The request stays on the device |
| The server said that another device had decrypted everything, and the app deleted the key for it | High | Only a device whose person turned encryption off ends it |
| The server said that nothing was encrypted yet, and the app sealed or sent the books again on its word | High | Refused once everything was sealed |
| The app forgot an encrypted account after signing out, and looked it up by the id from the server | High | It remembers the address and the typed sign-in name |
| The server refused the end of the key, kept it, and could show it later as if encryption were off | High | Every device asks, except the one whose end the server just accepted |
| Records made with a replaced key were still accepted | Medium | Refused once everything has the new key |
| A restored server lost the changes since its backup | Low | The devices send them again |

Limits that stay:

- The web app is served by the server and believes it. So does an app that never saw the account.
- The file of a statement is still accepted with a replaced key.
- While the records are sealed again with a new key, the old one still works.
- After a restore, a device that comes late does not notice versions that another device used again.

## Consequences

### Positive

- The server, its operator and its backups cannot read an encrypted account.
- The apps answer without the server, also with two million transactions ([measurements](../encryption.md#measurements)).

### Negative

- Losing every way to unlock loses the books. Nobody can reset them.
- Mails are read only while an app runs.
- Each device keeps a copy of the books, and its first load takes minutes for millions of transactions.
- The server still sees how many records there are, how large they are and when they change.
- A server that withholds records can hide changes. It cannot invent or change any, and a device notices when a record it knew goes back to an older version.
- Database backups from before the switch still have the plaintext.

## Alternatives Considered

| Alternative | Why rejected |
| --- | --- |
| Encrypted accounts in the browser | Two million transactions need 2 GB of memory and 6 s at each start, and the server could send a page that takes the key |
| Encrypting some fields only | Dates, amounts and names of shops say most of what there is to know |
| A search index on the server over hashed words | Shows which words repeat, and has no answer for amounts and dates |
| Merging changes field by field | Most conflicts are the same edit made twice. The later change wins, and a deletion wins over both |
| Unlocking with a security key | Later. RSAuth has no tested client for keys outside the browser yet ([rsauth#55](https://github.com/atb00ker/rsauth/issues/55)) |

## References

- [How to use it](../encryption.md)
- [How the apps and the server exchange records](../sync.md)
