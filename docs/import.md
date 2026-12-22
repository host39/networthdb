# Import From the Node App

`apps/import` copies the data of the Node app ([`v1`](https://github.com/host39/networthdb/tree/v1)) into this version ([ADR-008](./adr/008-import-from-the-node-app.md)). It only reads the old database and files. It has been tested with made-up data, not yet with a real installation.

## Before You Start

1. In the Node app, let every person turn off browser encryption for Account Number and Your Name. The server cannot read what a browser sealed, so those account numbers arrive empty and the username stands in for the name.
2. Restore a backup of the old database next to the live one, and copy the filestore. The import works on the live ones too, but a copy cannot change while you compare.
3. Set the [variables of the new server](./env.md), with the `SECRET_KEY`, `AUTH_OPAQUE_SETUP` and `AUTH_ENCRYPTION_KEY` it will run with. The import creates the tables if they are missing.

## Run It

| Variable | Required | Description |
| --- | --- | --- |
| `SOURCE_DATABASE_URL` | Yes | The old database: `postgres://user:password@host:5432/name`. A user with `SELECT` is enough |
| `SOURCE_SECRET` | When the Node app encrypted its data | Its `FILESTORE_SECRET` |
| `SOURCE_FILESTORE` | No | The folder of its filestore. Without it no statements are imported |

Put them in the environment file of the new server, or in the shell, not on the command line.

```bash
bash scripts/with-env.sh /path/to/api.env cargo run --release -p networthdb-import
```

The report shows for each person how many rows arrived, notes about what was left out, and a line that starts with `DIFFERENCE` for everything that does not match the source. With differences the command fails. No amounts are printed.

New people get an enrollment token, **shown once**. Each sets a password with their own token, which is valid for `AUTH_OPAQUE_ENROLL_HOURS` (72). An administrator can issue a new one.

To repeat the import, add `-- --replace`. It deletes the data of every imported person in the new app first, including anything they entered there. Accounts, passwords and enrollment tokens stay.

## What Does Not Arrive

| Data | Instead |
| --- | --- |
| Passwords, sessions, second factors, recovery codes and mails | A new password with the enrollment token, then set up again |
| Mail sources and jobs | Comes with [#11](https://github.com/host39/networthdb/issues/11) |
| Rules with look-around or back-references | Listed in the report; write them again without |
| Statements without any file, and files that no statement lists | Listed in the report |
| Monthly summaries | Computed from the transactions, and compared with the old ones |

A monthly statement is named after the month it covers. The Node app named it after the month after that.
