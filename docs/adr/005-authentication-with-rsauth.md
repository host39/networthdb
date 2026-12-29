# ADR-005: Authentication With rsauth

## Status

Accepted

## Context

NetworthDB holds the finances of several people. Each signs in and sees only their own data. Sign-in is easy to get subtly wrong: password storage, sessions, lockout, rate limits and role checks all need care, and the Node app carried its own code for each.

[rsauth](https://github.com/atb00ker/rsauth) is our shared authentication library for the same stack: sqlx and Postgres, an axum router and guard, its own `auth` schema and migrations, and typed contracts for the web app.

## Decision

- RSAuth owns authentication, sessions, roles, account administration and credential recovery policy. NetworthDB provides the account screens and passes sign-in and enrollment requests to RSAuth. It is pinned to a commit until RSAuth publishes a release.
- Administrators can issue password enrollment links. The shared email recovery flow is tracked in [#113](https://github.com/host39/networthdb/issues/113). A [vault recovery key](../encryption.md) opens encrypted books on a device and cannot recover a sign-in.
- **Schema.** `rsauth::migrate` runs before the application migrations. Application tables reference `auth.users (id)`; there is no other user table.
- **One adapter.** Outside the composition root, only `packages/middleware` names rsauth types. It turns rsauth's caller into the `UserId` of the core and rsauth's errors into the error body of the API. The core does not know rsauth.
- **Routes and guard.** rsauth's router is mounted under `/api`, and its guard in front of every `/api/v1` route. The guard reloads the account on each request, so a disabled account or a revoked session loses access at once.
- **Passwords.** Sign-in uses OPAQUE: the server never sees a password.
- **One address.** A sign-in and the answer of a security key are made for the address that the client sends to. Only the server with that `AUTH_PUBLIC_URL` accepts them, so another server cannot pass them on.

## Consequences

### Positive

- Security fixes and new sign-in methods arrive with a version bump.
- Roles, error codes and account screens behave like in our other apps.

### Negative

- NetworthDB follows rsauth's releases and their [upgrade steps](https://github.com/atb00ker/rsauth/blob/main/CHANGELOG.md).
- OPAQUE needs a client that speaks it: a password cannot be sent with `curl`.

## Alternatives Considered

| Alternative | Why rejected |
| --- | --- |
| Port the sign-in code of the Node app | Security-sensitive code that only this app would maintain |
| A hosted identity provider only | Self-hosted installations need local accounts; rsauth accepts OpenID Connect providers when one exists |

## References

- [rsauth integration guide](https://github.com/atb00ker/rsauth/blob/main/docs/integration.md)
- [ADR-001: Domain-Driven Design and Clean Architecture](./001-domain-driven-design.md)
- [ADR-002: Database Migrations and Local Seed](./002-database-migrations-and-seed.md)
