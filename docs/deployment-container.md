# Container Deployment

The [API image](../apps/api/Dockerfile) runs a static Rust server as UID and GID `10001`. The `scratch` image contains only `/server` and a CA bundle. It needs PostgreSQL and an external reverse proxy for HTTPS. Serve the web bundle separately.

## Build and Run

Build from the repository root after reviewing the embedded SQL in `packages/database/migrations/`.

```bash
docker build -f apps/api/Dockerfile -t networthdb-api .
```

Create the PostgreSQL database first. Store the [API environment](./env.md) outside the repository, for example in a protected `/etc/networthdb/api.env` file. Set `ENVIRONMENT=production` and supply `AUTH_PUBLIC_URL`, your own `SECRET_KEY`, `AUTH_OPAQUE_SETUP` and `AUTH_ENCRYPTION_KEY`, `AUTH_TRUSTED_PROXIES`, `DB_HOST`, `DB_PORT`, `DB_NAME`, `DB_USER` and `DB_PASSWORD`. Use a hostname reachable from the container. PostgreSQL TLS verification defaults to on in production. For a private CA, mount its certificate read-only and set `DB_SSL_ROOT_CERT` to the path inside the container.

For a reverse proxy running on the host, publish the HTTP port on loopback.

```bash
docker run -d --name networthdb-api --read-only \
  --env-file /etc/networthdb/api.env \
  -p 127.0.0.1:3000:3000 networthdb-api
curl --fail http://127.0.0.1:3000/health/ready
```

Run the probe once the server logs `api.server.listening`. Terminate TLS at the proxy and forward requests to `http://127.0.0.1:3000`. For a proxy in Docker, use a shared private network and forward to `http://networthdb-api:3000` without publishing the port. Keep the API off the public network.

`AUTH_PUBLIC_URL` is the `https://` address of the proxy, not the one behind it. Sign-in only works at that address, and the web app needs `https://` for it too.

The server closes a connection that has not sent its request headers within 10 seconds, holds at most 1,024 connections at once (more wait to be accepted), and answers `408` with `REQUEST_TIMEOUT` when a request, including reading its body, takes longer than 30 seconds, or 15 minutes for a [restore](./adr/012-backup-archive.md) (`Limits` in `apps/api/src/helpers/serve.rs`, `REQUEST_TIMEOUT` in `packages/middleware/src/deadline.rs`). Change those values for long uploads or busy servers; the proxy's own timeouts should not be shorter. Statement uploads are up to 20 MiB and backups up to 512 MiB, so raise the proxy's limit for request bodies on `/api/v1/backup/restore`. The server holds a backup in memory while it restores it.

Run one server for each database. [Background jobs](./adr/011-statements-from-mail.md#decision) belong to the server that started them, and a second one would start them again.

## Migrations

By default (`AUTO_MIGRATE=true`), startup applies pending [migrations](./adr/002-database-migrations-and-seed.md) under a PostgreSQL advisory lock before binding the HTTP port. The database account needs schema migration privileges. Back up persistent data before upgrading. Startup never seeds data or changes roles.

To use an API account without schema privileges, run a one-off command with separate migration credentials before starting each release.

```bash
docker run --rm --read-only --env-file /etc/networthdb/migrate.env networthdb-api migrate
```

This invokes `/server migrate` and exits. Supply the same database and environment settings as the API with a user allowed to apply SQL.

Set `AUTO_MIGRATE=false` in the API environment and grant the runtime user `SELECT` on `_sqlx_migrations` alongside its application permissions. This mode requires an exact match between successful migration records and the embedded versions and checksums. Even an empty starter needs the history table created by the manual command. Missing history, a mismatch or a database failure stops startup before the server listens.

### Reporting Role

Set `DB_READONLY_PASSWORD` on the manual migration command to manage a reporting login named `<DB_NAME>_readonly`. Set `DB_READONLY_USER` to choose another name. Use migration credentials that can manage roles and change the database's connection grants. The command refuses to reuse a privileged role or one already granted rights in another database.

The command revokes `CONNECT` from `PUBLIC` on this database. Before enabling it, grant `CONNECT` explicitly to any runtime, backup or other login that relies on the default. On a shared PostgreSQL server, restrict connections to the other databases too. A database that still grants `CONNECT` to `PUBLIC` accepts every login by default.

If you previously used the shared `readonly` login, switch reporting clients to the new login and have your administrator revoke the old login's access to this database.

## Health Checks

Probe the server from the host or proxy. The runtime image has no shell or HTTP client.

| Probe | Path |
| --- | --- |
| Liveness | `GET /health` |
| Readiness | `GET /health/ready` returns `503` if PostgreSQL becomes unreachable after startup |

On `SIGTERM` the server stops accepting connections, gives in-flight requests 8 seconds to finish, drops the rest and closes the pool. `docker stop` kills a container after 10 seconds, so raise its `--time` together with `Limits::shutdown` in `apps/api/src/helpers/serve.rs`.

## Web App

```bash
pnpm install --frozen-lockfile
PUBLIC_API_URL=https://api.example.com pnpm --filter @networthdb/web build
```

Serve `apps/web/dist` from a static host with a fallback to `index.html` for client-side routes. [pwa.md](pwa.md#serving-it) has the headers that the installed web app needs. Add the web origin (`https://app.example.com`) to the API's `CORS_ALLOWED_ORIGINS`.
