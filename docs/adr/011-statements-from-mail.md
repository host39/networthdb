# ADR-011: Statements From Mail

## Status

Accepted

## Context

Banks send most statements by mail. Fetching them takes minutes, needs the password of a mailbox, and handles mails that were not picked by a person. The Node app kept its jobs in memory and in a second process.

## Decision

- A mail source is an IMAP mailbox or a Thunderbird profile. Its settings are sealed as one value with the [server key](./007-secrets-sealed-on-the-server.md), and the API never returns the password. Changing the server or the user name asks for the password again, so a stolen session cannot send it elsewhere.
- IMAP runs over TLS with certificates of public authorities only. The mailbox is opened read-only, and no mail is marked as read.
- Thunderbird profiles are read from the folder in `THUNDERBIRD_DIR`. A source names one profile in it and nothing outside.
- Each account matches a subject and an allowed sender address or domain. Its owner can override the bank's defaults for a trusted forwarding address. Sender matching uses the address in the message's From header.
- Attachments that match wait for review. The review shows the sender and filename. Acceptance checks the file and only then imports it into the ledger. The app's transaction CSV format is refused for mail attachments.
- The pending queue belongs to the server or device that fetched the mail. The server seals the metadata and file, and the device keeps them in its encrypted local store. A pending attachment does not claim a statement's period or format.
- A sync is a job in the `sync_jobs` table. The API process works jobs off itself, up to four at once and one for each person, because mail servers limit connections. It saves the progress after each mail.
- A sync skips a file already waiting for review. An accepted statement keeps the first file of each kind. A job that a restart cut off starts over, up to three times.
- When a file cannot enter the review queue, the job reports a warning and checks the next mail. When a pending file cannot be read, the review shows the error.

## Consequences

### Positive

- One process and one database. Nothing is lost when either stops.
- A sync can be repeated or cancelled at any time without duplicates.

### Negative

- Only one server may run on a database. Several would need leases on the jobs.
- Everyone with an account can use every profile in `THUNDERBIRD_DIR`. Leave it unset on a server for people who should not read each other's mail.
- Mail servers with a certificate of their own do not work, and neither does signing in with OAuth. Gmail needs an app password.

## Alternatives Considered

| Alternative | Why rejected |
| --- | --- |
| A separate worker process | A second thing to deploy, for a few minutes of work a month |
| A message queue | Postgres already keeps the jobs safely |
| Any path for a Thunderbird profile | Anyone with an account could read files of the server |

## References

- [Environment variables](../env.md)
- [ADR-009: Reading Bank Statements](./009-reading-bank-statements.md)
