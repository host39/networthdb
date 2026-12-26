# Data on the Server

What a NetworthDB server stores, field by field, and what [end-to-end encryption](./encryption.md) covers. This page follows the schema and the code as of December 2026. Accounts, sessions and keys are in [RSAuth's page](https://github.com/atb00ker/rsauth/blob/main/docs/server-data.md).

Encryption is a switch for the whole account and off by default. It works in the Linux and Android apps only. An encrypted account has its books in `sealed_records` and `sealed_files` and in no other table. Everything is in PostgreSQL.

## Fields

"Sealed by the server" means encrypted in the database with `SECRET_KEY`, which the server has ([ADR-007](./adr/007-secrets-sealed-on-the-server.md)).

| Data | Fields | Encryption off | Encryption on |
| --- | --- | --- | --- |
| Accounts | Label, bank, type, variant, opening and closing date | Readable | Encrypted |
| Account secrets | Account number, passwords of statement files, matching rules | Sealed by the server | Encrypted |
| Transactions | Amount, date, description, reference number, accounts, category, tags | Readable | Encrypted |
| Categories and tags | Names and hierarchy | Readable | Encrypted |
| Rules | Titles, descriptions, conditions and actions | Readable | Encrypted |
| Statements | Period, opening and closing balance, account | Readable | Encrypted |
| Statement files | PDF, CSV, Excel or ZIP | Sealed by the server. Size and format are readable | Encrypted |
| Mail attachments awaiting review | Filename, sender, sent date, suggested month, annual statement flag and attachment bytes | Sealed by the server | Kept in the encrypted local store of the app that fetched the mail |
| Mail sources | Label | Readable | Encrypted |
| Mail sources | Server, user name, password, folder | Sealed by the server | Encrypted |
| Mail sync jobs | Account, times, counts, warnings and errors | Readable | Not on the server. An app reads the mail |
| Settings | Choices of the apps | Readable | Encrypted |

Transactions stay readable without encryption because the server searches them and adds them up.

For mail fetched by the server, `statement_mail` stores each pending attachment's ID, owner and account IDs, file size and digest in readable columns. The digest identifies a file already in the account's review queue. An attachment enters the synced books only once it is imported as a statement. See [Statements From Mail](./adr/011-statements-from-mail.md).

## Fields That Are Never Encrypted

| Field | Why the server needs it | What it tells |
| --- | --- | --- |
| `sealed_records.kind` | Checks that turning on is complete | How many accounts, transactions, statements, mail sources and so on there are |
| `id`, `version`, `updated_at` | Sync and conflicts | When somebody works on the books, and when an import happened |
| `kid` and the size | Refuses content under a replaced key | Sizes of records in steps of 256 bytes. The size of a statement file is exact |
| `sealed_accounts.phase` | Turning on and off can be interrupted | Whether the account is encrypted, or on its way |

## Where End-to-End Encryption Does Not Apply

| Case | Why |
| --- | --- |
| The web app | The server delivers it, and two million transactions do not fit into a page |
| Reading mail on the server | The server would need the mail password. For an encrypted account an app does it |
| The mail provider | It has the statements anyway |
| Access tokens and [MCP](./mcp.md#encrypted-accounts) on the server | They read through the server. The Linux app offers the same tools |
| AI assistants | They read what they ask for, wherever the tools run |
| A [backup archive](./adr/012-backup-archive.md) that a person saves | It is as readable as the person made it |
| Sign-in and administration | The server does these before anybody unlocks |

## Leftovers and Copies

- Turning encryption on deletes the readable books once every record and file has a sealed one.
- Database backups from before keep what they had, and so do write-ahead logs and unused space in PostgreSQL until they are overwritten.
- The request log has the method, path, status and duration of each request, never a body or query.

## Differences From the Design

Found while writing this page and not changed.

1. [What the server still sees](./encryption.md#what-the-server-still-sees) names the number of records, but not that the server can count each kind, such as transactions and accounts, apart. ADR-015 does say that the kind is readable.
