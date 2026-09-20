# Production Deployment

Run NetworthDB on bare metal with Docker Compose. Local development still uses the repo-root [`docker-compose.yml`](../docker-compose.yml) (Postgres, Valkey, Mailpit) and [`make dev`](../docs/DEV.md).

This stack includes **Postgres (TLS)**, **Valkey**, **API**, and **Copilot (HTTP MCP)**. It does **not** include a web server or Mailpit: serve the web UI yourself (see [Web UI](#web-ui)) and configure real SMTP in `env/api.env`.

## Prerequisites

- Docker Engine with Compose v2
- A host web server that terminates HTTPS, serves the web UI, and proxies `/api/` to the API (this stack publishes plain HTTP on `127.0.0.1` only)
- DNS and TLS certificates for your public hostname (WebAuthn and recovery links require HTTPS)

## Quick Start

From the repository root:

```bash
cd deploy
cp env/compose.env.example env/.env
cp env/api.env.example env/api.env
cp env/copilot.env.example env/copilot.env
cp env/postgres.env.example env/postgres.env
```

Edit the copied files:

1. Set strong passwords in `env/postgres.env` and matching `POSTGRES_*` / `POSTGRES_RO_*` in `env/api.env` and `env/copilot.env`.
2. Generate secrets: `openssl rand -hex 32` for `MFA_SECRET` and `FILESTORE_SECRET` in `env/api.env`.
3. Set `WEBAUTHN_RP_ID`, `WEBAUTHN_RP_ORIGINS`, `CORS_ALLOW_ORIGINS`, and `RECOVERY_APP_BASE_URL` to your public `https://` origin.
4. Set `SMTP_HOST`, `SMTP_PORT`, and `SMTP_FROM` for your mail relay (see [SMTP](#smtp) below).
5. Set `BOOTSTRAP_ADMIN_USERNAME` and `BOOTSTRAP_ADMIN_PASSWORD` for the first administrator (only when the database has no users).

Build and start:

```bash
docker compose --env-file env/.env up -d --build
```

Compose reads `env/.env` for host port substitution (`API_HTTP_PORT`, `COPILOT_HTTP_PORT`). Service config uses the other files under `env/`.

Verify:

- Health: `http://127.0.0.1:${API_HTTP_PORT:-8000}/health`
- Copilot HTTP MCP (localhost only): `http://127.0.0.1:${COPILOT_HTTP_PORT:-8002}/mcp`

Once the [web UI](#web-ui) is served, sign in with the bootstrap administrator, create other users from the UI, then remove `BOOTSTRAP_ADMIN_PASSWORD` from `env/api.env` and redeploy if you change env files.

## Architecture

| Service | Role |
| --- | --- |
| `postgres` | Application database with self-signed TLS inside the stack |
| `valkey` | Sessions and auth rate limits |
| `migrate` | One-shot migrations, read-only role, bootstrap admin, seed SQL |
| `api` | Bun HTTP API (`qpdf` for statement PDFs); published on `127.0.0.1` only |
| `copilot` | Optional HTTP MCP; published on `127.0.0.1` only |

Postgres and Valkey are **not** published on the host, so they can coexist with other Docker stacks. Compose project name is `networthdb-deploy` (separate volumes from dev).

## Environment Files

| File | Purpose |
| --- | --- |
| `env/.env` | Host ports (`API_HTTP_PORT`, `COPILOT_HTTP_PORT`) |
| `env/api.env` | API and migrate job (full variable list in [ENVIRONMENT.md](../docs/ENVIRONMENT.md)) |
| `env/copilot.env` | Copilot MCP |
| `env/postgres.env` | Postgres container credentials |

Committed `*.env.example` files are templates; real files under `deploy/env/` (including `env/.env`) are gitignored.

## Web UI

The web app is a static bundle. Build it from the repository root and serve the output with any web server:

```bash
bun install --frozen-lockfile
bun run --filter @ndb/web build
```

The bundle lands in `src/apps/web/dist`. Your web server must:

- Serve `index.html` for unknown paths (the app routes in the browser).
- Proxy `/api/` to the API on `127.0.0.1:${API_HTTP_PORT:-8000}`, same origin as the bundle.
- Send a strict `Content-Security-Policy`. The app holds encryption keys in the browser, so this is the main defense against script injection.

[`nginx.example.conf`](nginx.example.conf) is a sample that does all three. It is not used by this stack. With one proxy in front of the API, set `TRUSTED_PROXY_HOPS=1` in `env/api.env` so rate limiting sees the real client address.

## Volumes

| Volume | Data |
| --- | --- |
| `postgres_data` | Database files |
| `postgres_ssl` | Generated Postgres TLS certificate |
| `valkey_data` | Valkey AOF |
| `filestore_data` | Vault files and backup staging (`FILESTORE_PATH`) |

## SMTP

Recovery emails carry sign-in links, so production refuses to send them in the clear:

- `SMTP_TLS`: `starttls` (the production default; refuses to send if the server offers no TLS) or `implicit` (TLS from connect, usually port 465). `none` is refused in production.
- `SMTP_USERNAME` and `SMTP_PASSWORD`: set both for a relay that needs SMTP AUTH; leave both empty for one that does not.

See [ENVIRONMENT.md](../docs/ENVIRONMENT.md) for every `SMTP_*` setting.

## Operations

```bash
# Logs
docker compose --env-file env/.env logs -f api

# Re-run migrations after upgrading images (migrate is one-shot; run manually if needed)
docker compose --env-file env/.env run --rm migrate

# Stop
docker compose --env-file env/.env down

# Stop and remove data volumes (destructive)
docker compose --env-file env/.env down -v
```

## Production Requirements

With `ENVIRONMENT=production`, the API requires:

- `POSTGRES_SSLMODE` other than `disable` (use `require` with the bundled Postgres image)
- `FILESTORE_PATH` and `FILESTORE_SECRET`
- `WEBAUTHN_RP_ID` and `WEBAUTHN_RP_ORIGINS`
- No `*` in `CORS_ALLOW_ORIGINS`

Dev seed users (`admin` / `manasi` / `usher`) are **not** created in production; use bootstrap admin or an existing administrator to add users.

## Further Reading

- Variable reference: [docs/ENVIRONMENT.md](../docs/ENVIRONMENT.md)
- Local development: [docs/DEV.md](../docs/DEV.md)
