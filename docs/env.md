# Environment Variables

`make setup` copies the samples when the targets are missing:

| App | Sample | Target |
| --- | --- | --- |
| API | `apps/api/.env.sample` | `apps/api/.env.local` |
| Web | `apps/web/.env.example` | `apps/web/.env.local` |

Rust binaries read the process environment only. `scripts/with-env.sh <file> <command>` loads a file first (variables already set in the shell win), which is how `make dev`, `make migrate`, `make seed`, and the [Postgres tests](../CLAUDE.md#local-checks) use `apps/api/.env.local`.

Invalid or missing variables stop the process with a dotted key and every offending name, for example `api.config.env.invalid ENVIRONMENT, PORT`.

## API (`apps/api/.env.local`)

| Variable | Required | Default | Description |
| --- | --- | --- | --- |
| `ENVIRONMENT` | Yes | none | `local`, `development`, `staging`, or `production` |
| `HOST` | No | `127.0.0.1` | Bind address (`0.0.0.0` in containers) |
| `PORT` | No | `3000` | HTTP port |
| `LOG_LEVEL` | No | `info` | `debug`, `info`, `warn`, or `error` |
| `PROGRAM_TIME_ZONE` | No | `UTC` | IANA time zone for reports from programs that omit the local date, such as `Asia/Kolkata` |
| `SECRET_KEY` | Yes | none | Seals account numbers, file and mail passwords, and statement files: 32 bytes as base64 (`openssl rand -base64 32`). The sample's key is refused outside `local`. Losing it loses those values, so back it up apart from the database ([ADR-007](./adr/007-secrets-sealed-on-the-server.md)) |
| `THUNDERBIRD_DIR` | No | none | Folder with the Thunderbird profiles that this server may read, for [statements from mail](./adr/011-statements-from-mail.md). Everyone with an account can use every profile in it. Mount it read-only in a container |
| `CORS_ALLOWED_ORIGINS` | No | none | Comma-separated origins browsers may call from, each exactly as the browser sends it: scheme, host, and a port unless it is the default (`https://app.example.com`, `tauri://localhost`). No wildcards, paths, trailing slashes, or default ports (`:443` for `https`); an entry in another form stops the server at startup. `http://localhost` and `http://127.0.0.1` on any port are always allowed in `local` |
| `AUTO_MIGRATE` | No | `true` | Apply pending migrations before listening. `false` requires [manually applied migrations](./deployment-container.md#migrations) and only verifies their history |
| `DB_HOST` | Yes | none | Postgres host |
| `DB_PORT` | Yes | none | Postgres port |
| `DB_NAME` | Yes | none | Postgres database name |
| `DB_USER` | Yes | none | Postgres username |
| `DB_PASSWORD` | Yes | none | Postgres password (inject from your secret store outside `local`) |
| `DB_SSL` | No | off for `local`, on elsewhere | `true` or `false`; overrides the default |
| `DB_SSL_ROOT_CERT` | No | bundled Mozilla roots | PEM file with the CA that signed the server certificate (for example a cloud provider bundle) |
| `DB_READONLY_USER` | No | `<DB_NAME>_readonly` | Optional name for the database's reporting role. Use up to 63 ASCII letters, digits and underscores, starting with a letter or underscore |
| `DB_READONLY_PASSWORD` | No | none | Set to create or update the reporting role during `make migrate` or `server migrate`. Omit both settings to skip role management |

With SSL on, connections use `verify-full`: the certificate must chain to a trusted root and match `DB_HOST`.

## Migrate and Seed Binaries

The local `migrate` binary and `server migrate` apply migrations even when `AUTO_MIGRATE=false`. Only these manual commands use `DB_READONLY_*`. Avoid passing those credentials to the running API. See [reporting role setup](deployment-container.md#reporting-role) for database access requirements.

The manual commands and `seed` use the database connection settings above. Only `seed` reads `SEED_*` variables.

| Variable | Required | Default | Description |
| --- | --- | --- | --- |
| `ENVIRONMENT` | Yes | none | `seed` refuses to run in `production` |
| `LOG_LEVEL` | No | `info` | Log level |
| `SEED_DIR` | No | `packages/database/seed` | Root folder that holds seed folders |
| `SEED_SKIP_IF_POPULATED` | No | none | `1` enables `SEED_SKIP_QUERY` |
| `SEED_SKIP_QUERY` | No | none | SQL returning one boolean; `true` skips seed |

## Authentication

Sign-in is [rsauth](https://github.com/atb00ker/rsauth) ([ADR-005](./adr/005-authentication-with-rsauth.md)). Its routes are under `/api/auth` and `/api/admin`; every `/api/v1` route needs `Authorization: Bearer <session token>`, or an [access token](./mcp.md#access-tokens) on most of them. The first account becomes the administrator with the setup token. These are the settings you need; the [rsauth reference](https://github.com/atb00ker/rsauth/blob/main/docs/reference.md) has the rest.

| Variable | Required | Default | Description |
| --- | --- | --- | --- |
| `AUTH_PUBLIC_URL` | Yes | none | Address of the API as clients reach it, in lowercase and without a path: `https://money.example.com`. It is the one in `PUBLIC_API_URL` and the one people enter in the apps. A sign-in made for another address is refused, so everybody has to use the same one. `http://` works for `localhost` only |
| `AUTH_OPAQUE_KEY` | Yes | none | Server setup of password sign-in. `server opaque-setup` prints a new one. Every password depends on it, so keep it for good and back it up |
| `AUTH_ENCRYPTION_KEY` | Yes | none | Seals display names: 32 bytes as base64url (`openssl rand -base64 32 \| tr '+/' '-_' \| tr -d '='`) |
| `AUTH_SETUP_TOKEN` | No | random, logged once at startup | Makes the first account the administrator. The sample's value is refused outside `local` |
| `AUTH_METHODS` | No | `password` | Add `email` to enable RSAuth email sign-in and make email password recovery available |
| `AUTH_PASSWORD_MIN_LENGTH` | No | `15` | The minimum length for new passwords. The web client reads the server's value |
| `AUTH_PASSWORD_RECOVERY_URL` | With email password recovery | none | The public web URL ending in `/recover-password`. Use HTTPS, and leave the fragment empty |
| `AUTH_EMAIL_SECRET` | With email sign-in | none | RSAuth email challenge secret. Keep the same random secret on every API instance |
| `AUTH_SMTP_URL` and `AUTH_SMTP_FROM` | With email delivery | none | The RSAuth SMTP connection URL and sender address. Use TLS or required STARTTLS |
| `AUTH_REGISTRATION` | No | `off` | Sign-ups after the first account: `off`, `pending` (an administrator approves) or `open` |
| `AUTH_OPAQUE_ENROLL_HOURS` | No | `72` | How long an enrollment token is valid |
| `AUTH_ACCESS_TOKENS` | No | `false` | `true` lets people make access tokens, which the [MCP server](./mcp.md) needs |
| `AUTH_ACCESS_TOKEN_MAX_DAYS` | No | `365` | Longest life of a new access token |
| `AUTH_MFA` | No | `false` | `true` lets people add an authenticator app and recovery codes under Settings, Security |
| `AUTH_MFA_KEY` | With `AUTH_MFA` | none | Seals the authenticator secrets: 32 bytes as base64url, made like `AUTH_ENCRYPTION_KEY`. Losing it makes every authenticator unusable |
| `AUTH_MFA_ISSUER` | No | `NetworthDB` | Name of this server in authenticator apps |
| `AUTH_MFA_REQUIRED_ROLES` | No | none | Roles that cannot sign in without a second step, such as `administrator` |
| `AUTH_MFA_WEBAUTHN` | No | `false` | `true` adds security keys and passkeys as a second step |
| `AUTH_WEBAUTHN_RP_ID` | With `AUTH_MFA_WEBAUTHN` | none | Domain of the web app (`money.example.com`), or `localhost` |
| `AUTH_WEBAUTHN_ORIGINS` | With `AUTH_MFA_WEBAUTHN` | none | Comma-separated origins of the web app (`https://money.example.com`) |
| `AUTH_TRUSTED_PROXIES` | Behind a proxy | none | Addresses of the reverse proxy. Without it every client shares one address in the rate limits |

The values in `.env.sample` are public. Make your own for every installation.

A misspelled `AUTH_*` setting stops the start, and so does one of a feature that is off, such as `AUTH_MFA_KEY` without `AUTH_MFA=true`.

Public routes (no token required): `/`, `/health`, `/health/ready` and the sign-in routes of rsauth. In `local`, `/doc` and `/ui` are open too; elsewhere they do not exist ([OpenAPI](./openapi.md)).

## Web (`apps/web/.env.local`)

| Variable | Required | Default | Description |
| --- | --- | --- | --- |
| `PUBLIC_API_URL` | No | Page origin in production, `http://localhost:3000` in development | Base URL for API requests from the browser (inlined at build time) |

## MCP Server

The AI client passes these to the [MCP server](./mcp.md) that it starts.

| Variable | Required | Default | Description |
| --- | --- | --- | --- |
| `NETWORTHDB_URL` | Yes | none | Address of the API, `https://money.example.com`. `http://` works for `localhost` only |
| `NETWORTHDB_TOKEN` | Yes | none | Access token |
