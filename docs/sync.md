# Sync of Encrypted Accounts

How the apps (`packages/device/src/encryption`) and the server (`apps/api/src/routes/encryption.rs`) exchange the records of an account with [end-to-end encryption](./encryption.md). The server compares versions and phases and never looks inside a record.

## Records

A record is one account, category, tag, import, transaction, rule group, rule, statement, mail source or the settings. The app seals its JSON with RSAuth, bound to the account, the kind and the id. A counter inside the content goes up with each change, so an old copy that the server sends again is noticed. A deleted record stays as an empty one.

Every change of a record takes the next version of the account.

- **Read**: `GET /api/v1/encryption/records?after=` answers with up to 2,000 records after a version, in order. A new device starts at 0, others go on where they stopped.
- **Write**: each change names the version it was made from. When the server has another one, it refuses that change with `null` and stores the others. The device then reads the newer record, settles the conflict and tries again.
- **Files** of statements are sealed on their own. A file goes up before the record that names it and is fetched when somebody opens it.

## Conflicts

The later change of a record wins, and a deletion wins over any change. After the last page the device brings together what belongs together: a deleted category or account leaves the records that used it, and of two statements for the same month the first stays, with the files of both.

## Phases

| Phase | Plaintext | Sealed records | Meaning |
| --- | --- | --- | --- |
| none | Complete | None | Not encrypted |
| `sealing` | Complete, does not change | Arriving | An app encrypts |
| `sealed` | None | Complete | Encrypted |
| `opening` | Arriving | Complete, do not change | An app decrypts |
| `opened` | Complete | None | Only the key is left to delete |

One side is complete in every phase, so stopping anywhere loses nothing. The server deletes the plaintext only when each record and file has a sealed one, and the key only when nothing is sealed with it. The app keeps what it started in its database and goes on at the next start. Another device can take over, or go back while the plaintext is complete.

Replacing the key needs no phase. The new key holds the old ones, and the app seals every record again.

Phases are what the server says, so a device checks them. Once it saw everything sealed with the current key, it refuses `none` and `sealing`, and it signs the end of the key only when its own person turned encryption off. It asks RSAuth first whether the key could be deleted, since a signed end cannot be taken back.

A signed end that the server shows proves nothing about today: the server may have refused it once and kept it. So only the device whose end was just accepted goes on without encryption. Every other device asks its person, and so does this one when the answer got lost.

## A Restored Server

When the version of the account on the server is lower than the one that the device knows, the server lost changes. The device reads everything again and sends what it has and the server lacks, files included.

## Tests

`apps/api/src/routes/tests_device.rs` runs whole apps against a server with Postgres and cuts the connection at each request, once before the server gets it and once before the app gets the answer. The tests about a lying server change its answers on the way.
