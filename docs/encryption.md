# End-to-End Encryption

An encrypted account can only be read in your apps. Neither the server nor whoever runs it can open your books. [ADR-015](./adr/015-end-to-end-encryption.md) has the reasons.

## Turn It On

Open the [Linux](../apps/dca/README.md) or [Android](../apps/apk/README.md) app, then Settings, Encryption. Write the recovery key down before you go on. It opens the account when nothing else does. **Whoever loses every way to unlock loses the books, and nobody can bring them back.**

What changes:

- The account no longer opens on the web.
- Access tokens no longer reach your books on the server. [AI clients](./mcp.md#encrypted-accounts) use the Linux app instead.
- Mails are read for statements while an app runs, not by the server.
- Old backups of the server's database keep what they had. Ask the operator to delete them.

The same page turns encryption off, replaces the key and manages the ways to unlock. If the server refuses to turn it off, choose Stay Encrypted on that device: it encrypts everything again. Replace the key when somebody else may have it. You can close the app at any time, it goes on where it stopped.

## Unlock

| Way | Note |
| --- | --- |
| Recovery key | Always there, and can be replaced |
| Sign-in password | Signing in unlocks the account too. After an administrator resets the password, add it again |
| Passphrase | A secret only for unlocking |

A device that unlocked the account once keeps the key in the secret store of the system, until you sign out. Signing out deletes the books and the key from the device.

## What the Server Still Sees

Your sign-in, how many records and files there are, how large they are and when they change.

## When the Server Lies

An app remembers which sign-in names were encrypted at an address, also after signing out. If the server later says that such an account is not encrypted, or refuses the session, the app stops and sends nothing. Turning encryption off takes a person at one of the devices. Every other device then asks once whether you did so, and sends nothing until you say yes. Records that somebody makes with a replaced key are refused.

The web app comes from the server, so it cannot protect against it. An app that never saw the account has to believe the server the first time. [ADR-015](./adr/015-end-to-end-encryption.md#a-server-that-lies) lists the limits.

## For Operators

There is nothing to set up, and each person decides for their own account. Encrypted records and files are in Postgres, so a database backup has them.

## Measurements

One account with 2,000,000 made-up transactions on a desktop with 4 processor cores. The database takes 1 GB, and the app needs about 4 minutes to write it once.

| What | Time |
| --- | --- |
| Newest transactions, first time after a start | 8 ms |
| Transactions of one account | 10 ms |
| A word that every transaction has | 31 ms |
| A rare word with a number | 0.35 s |
| A word with an account, dates and amounts | 0.3 s |
| A word that most have, with an account | 0.4 s |
| An amount | 0.2 s |
| A word that nothing has | 1 ms |
| Dashboard over all time | 0.7 s |
| Balances of all accounts | 0.5 s |
| Totals of one account over all time | 1.5 s |

The app counts at most 50,000 matches of a search and then says "More Than 50,000". No phone was measured yet, so start with fewer transactions there.

`MEASURE=2000000 cargo test --release -p networthdb-device --lib -- --ignored --nocapture measure` measures again.
