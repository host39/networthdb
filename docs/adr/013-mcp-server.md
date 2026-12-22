# ADR-013: MCP Server

## Status

Accepted

## Context

The Node app had an MCP server for AI assistants. It signed in with a password that the user typed into the chat, and it read the database with SQL. An assistant can be misled by a text it reads, such as the description of a transaction.

## Decision

- `apps/mcp` is a program of its own that the assistant starts on the user's device and talks to over stdin and stdout. It is a client of the API and knows neither the core nor the database.
- It signs in with an [RSAuth access token](https://github.com/atb00ker/rsauth/blob/main/docs/adr/022-personal-access-tokens.md). The user picks its scopes and its end, and can revoke it.
- The API checks the scopes, not the MCP server. The routes that assistants need take a session or a token: `read` for `GET`, `write` for all else. `session_or_token` in `packages/middleware` picks RSAuth's guard by the kind of credential.
- Backups, mail sources and client settings take sessions only. A backup is every record at once, and a mail source says where the server sends a password.
- A tool is a name, a route and a description. Its input schema comes from the contract of the route, so the two cannot drift apart. The names are those of the Node app.
- An argument that a tool does not know is refused. The API would ignore a misspelled `dryRun` and change the ledger.
- Passwords of statement files are removed from the answers.

## Consequences

- One place decides what a token may do, for the MCP server and for scripts.
- Scopes are coarse. A token with `write` can delete an account.
- The program must be installed on each device. Serving it over HTTP for web assistants would need an OAuth sign-in and is left out.

## Alternatives Considered

| Alternative | Why rejected |
| --- | --- |
| Tools inside the API | Needs an OAuth sign-in of its own, and assistants on the device work without it |
| The SQL tool of the Node app | Needs a database connection on the device and goes around the API |
| The `rmcp` crate | The program needs four methods of the protocol |
| A second set of routes for tokens | The same handlers under two addresses, twice in the OpenAPI document |
