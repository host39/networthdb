# ADR-014: Linux and Android Apps

## Status

Accepted

## Context

An account with end-to-end encryption ([#27](https://github.com/host39/networthdb/issues/27)) leaves the server nothing to search or add up, and a browser cannot hold two million transactions. Such an account needs programs on the device that keep a database of their own. They should look and work like the web app, and be one more way to use an account that is not encrypted.

## Decision

- Both apps are Tauri shells around `apps/web`, as in our other projects. `packages/native` is the shell and `apps/dca` and `apps/apk` add what only Linux or Android needs.
- The page has no network of its own. It hands every request to one command, and `packages/device` answers it. It sends the request to the server, or answers from the device for an [encrypted account](./015-end-to-end-encryption.md). The screens cannot tell the difference.
- `packages/routes` holds the `/api/v1` routes over the services of the core and knows no storage. The server runs them over Postgres. The apps run the same routes and services over the database on the device, so no rule is written twice.
- Requests and answers cross to the page as raw bytes through a command, not through a URL scheme of the app, because Android's web view drops the body of such requests.
- TLS uses aws-lc-rs with the hybrid key exchange `X25519MLKEM768` first, like RSAuth. The desktop trusts the certificates of the system, Android those built into the app.

## Consequences

- One set of screens and one set of rules for the web and both apps.
- An answer reaches the page as a whole. The API has no streams, so nothing is lost.
- A server with a certificate of its own authority works with the Linux app only. Android would need its certificate store, which Rust cannot read without more code.
- Security keys cannot be used in the apps yet. A key belongs to the address of the web app, and the apps have none.
- Builds are signed with a debug key. Publishing in a store is not planned.

## Alternatives Considered

| Alternative | Why rejected |
| --- | --- |
| Encrypted accounts in the browser | Measured at two million transactions, a browser needs 2 GB of memory and 6 s at each start |
| Native screens | The same screens written three times |
| Calling the server from the page | Needs CORS for the apps, and the answers of an encrypted account come from Rust anyway |
