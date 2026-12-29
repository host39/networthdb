<!-- markdownlint-disable MD033 MD041 -->

<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/brand/logo/svg/networthdb-mark-white.svg" />
  <img src="docs/brand/logo/svg/networthdb-mark.svg" width="88" height="88" alt="" />
</picture>

# NetworthDB

[![Code quality](https://github.com/host39/networthdb/actions/workflows/code-quality.yml/badge.svg)](https://github.com/host39/networthdb/actions/workflows/code-quality.yml)
[![License](https://img.shields.io/badge/license-PolyForm%20Noncommercial%201.0.0-lightgrey)](./LICENSE)

</div>

One place for bank accounts, statements and other personal finance information. A Rust API and a React web app, built from the shared [Rust template](https://github.com/atb00ker/template-rust-init).

> [!NOTE]
> The app is being rebuilt in Rust. The complete Node app is on the [`v1` branch](https://github.com/host39/networthdb/tree/v1). [Workflow inventory](./docs/parity.md) lists what has moved and what differs.

---

## Prerequisites

- Rust stable (see `rust-toolchain.toml`; rustup installs it on first build)
- Node.js 22 (see `.nvmrc`) and pnpm 10
- Docker (for the local Postgres database)
- Make (optional, recommended)
- Optional: [`watchexec`](https://github.com/watchexec/watchexec) (`cargo install --locked watchexec-cli`) to restart the API on change

---

## Quick Start

```bash
make setup          # install, copy .env.local files, start Postgres, migrate + seed
make dev            # Postgres, API on :3000 + web on :4000
```

The API applies pending PostgreSQL migrations before listening. For manual deployment, see [migration settings](./docs/deployment-container.md#migrations).

Open <http://localhost:4000>. The first person to create an account, with the setup token from `apps/api/.env.local`, becomes the administrator. In `local`, the OpenAPI document is at <http://localhost:3000/doc> and Swagger UI at <http://localhost:3000/ui>.

For a single app:

```bash
make dev-api        # starts Postgres, API only on :3000
make dev-web        # web only on :4000
```

### Upgrade an Existing Local PostgreSQL 18 Volume

PostgreSQL 19 needs a fresh volume. If the local database has data you want to keep, stop the API and any other writers. In the PostgreSQL 18 checkout, using the same Compose project name as before, save a database dump and stop PostgreSQL.

```bash
networthdb_dump="$HOME/networthdb-pg18.dump"
(umask 077; set -o noclobber; docker compose exec -T postgres \
  pg_dump -U postgres -d networthdb -Fc > "$networthdb_dump") &&
  docker compose stop postgres
```

After the dump succeeds, switch to the PostgreSQL 19 checkout. If the database uses custom roles, recreate them on the new server before restoring. Pick an unused Compose project name and use it for future local start commands.

```bash
export COMPOSE_PROJECT_NAME=networthdb-pg19
docker compose up -d --wait postgres &&
  docker compose exec -T postgres pg_restore -U postgres -d networthdb \
    --exit-on-error --single-transaction < "$networthdb_dump" &&
  make dev
```

Keep the API settings from the original checkout, including its RSAuth settings. Check that you can sign in and read existing financial records before making changes on PostgreSQL 19. If verification fails, stop the new API and database and restart the PostgreSQL 18 checkout with its original project name and volume. Keep the dump and the old volume until the upgrade is verified.

---

## Make Commands

| Command | Description |
| --- | --- |
| `make install` | Install pnpm and Cargo dependencies |
| `make update` | Update dependencies within semver ranges |
| `make update-latest` | Update pnpm dependencies to latest stable; bump Cargo versions in `Cargo.toml` by hand |
| `make setup` | Install, copy env, start DB, migrate, seed |
| `make dev` | Start Postgres, then run API + web in parallel |
| `make dev-api` | Start Postgres, then run the API only |
| `make dev-web` | Run the web dev server only |
| `make migrate` | Apply migrations and optional readonly grants |
| `make seed` | Apply local SQL seed files |
| `make migrations` | Scaffold a migration pair (`name=create_widgets`) |
| `make contracts` | Regenerate TypeScript bindings from the Rust contracts |
| `pnpm db:stop` / `pnpm db:reset` | Stop or reset the Postgres container |
| `make test` | Rust and TypeScript unit tests |
| `make check` | Format, lint, type-check, run unit tests, and check dependency boundaries |
| `make audit` | Dependency advisories, licenses, and sources by `deny.toml`, plus `pnpm audit --prod` (needs [cargo-deny](https://github.com/EmbarkStudios/cargo-deny) and the network; the Security workflow runs the same) |
| `make build` | Release binaries + production web bundle |
| `make desktop` / `make apk` | Linux app (`.deb`) or Android app (APK) |
| `make dev-desktop` | Run the Linux app against the web dev server |
| `make native-check` | Formatting, Clippy and tests of the apps (needs WebKitGTK) |
| `make clean` | Wipe build output, dependencies, and the database volume |

Use `make help` to list targets available in this checkout, including optional native builds when present. The individual app READMEs cover their build prerequisites.

After `make update` or `make update-latest`, run `make check` to catch breaking changes. New versions do not wait before `1.0.0`; [dependency updates](./docs/dependency-updates.md) says how the wait comes back.

See [local checks](CLAUDE.md#local-checks) for Postgres and Bruno integration tests.

---

## Package Map

| Path | Package | Responsibility |
| --- | --- | --- |
| `apps/api` | `networthdb-api` | axum HTTP server, composition root, OpenAPI document and manual migration command |
| `apps/mcp` | `networthdb-mcp` | MCP server on the user's device, a client of the API for AI assistants ([how](./docs/mcp.md)) |
| `apps/dca` | `networthdb-dca` | Linux app, a Tauri window around the web app ([README](./apps/dca/README.md)) |
| `apps/apk` | `networthdb-apk` | Android app, the same window on a phone ([README](./apps/apk/README.md)) |
| `apps/web` | `@networthdb/web` | Web app for desktop and phone: Rsbuild, React Router and TanStack Query. It talks only to the API and bundles its fonts |
| `packages/core` | `networthdb-core` | Domain entities, services, ports, shared errors and types |
| `packages/routes` | `networthdb-routes` | The `/api/v1` routes over the services of the core, for any storage |
| `packages/device` | `networthdb-device` | What the apps do outside their window: the server they talk to, and the books of an [encrypted account](./docs/encryption.md) with their sync |
| `packages/native` | `networthdb-native` | Tauri shell of both apps, in its own Cargo workspace ([README](./packages/native/README.md)) |
| `packages/database` | `networthdb-database` | Postgres pool, env, migrations, seed, sqlx repositories |
| `packages/middleware` | `networthdb-middleware` | CORS, the rsauth adapter ([ADR-005](./docs/adr/005-authentication-with-rsauth.md)), error handler, request id, request logger |
| `packages/security` | `networthdb-security` | Seals secrets and statement files with the server key |
| `packages/cards` | `networthdb-cards` | What the credit cards of each bank offer, as files built into the program ([ADR-010](./docs/adr/010-card-benefit-catalogs.md)) |
| `packages/statements` | `networthdb-statements` | Reads the PDF, CSV, Excel and ZIP statements of Indian bank accounts and credit cards ([banks](./docs/statements.md), [ADR-009](./docs/adr/009-reading-bank-statements.md)) |
| `packages/backup` | `networthdb-backup` | Packs a backup into an encrypted ZIP archive and reads it back ([ADR-012](./docs/adr/012-backup-archive.md)) |
| `packages/mail` | `networthdb-mail` | Finds the mails with statements, in IMAP mailboxes and Thunderbird profiles ([ADR-011](./docs/adr/011-statements-from-mail.md)) |
| `packages/logger` | `networthdb-logger` | tracing subscriber (readable locally, JSON elsewhere) |
| `packages/contracts` | `networthdb-contracts` + `@networthdb/contracts` | Shared DTOs: OpenAPI schemas, TypeScript bindings, Zod schemas |

---

## Environment Variables

See [docs/env.md](./docs/env.md) for the full reference. `make setup` copies `apps/api/.env.sample` to `apps/api/.env.local` and `apps/web/.env.example` to `apps/web/.env.local`.

---

## Documentation

- **Product**: [idea](./docs/product/idea.md) and [requirements](./docs/product/requirements.md)
- **What the Node app did**: [workflow inventory](./docs/parity.md)
- **End-to-end encryption**: [how to use it](./docs/encryption.md), [the reasons](./docs/adr/015-end-to-end-encryption.md) and [the sync](./docs/sync.md)
- **Use it from an AI assistant**: [MCP server](./docs/mcp.md)
- **Architecture**: [docs/adr/001-domain-driven-design.md](./docs/adr/001-domain-driven-design.md) (layering, dependency rules, adding a domain end to end)
- **Rust backend stack**: [docs/adr/003-rust-backend-stack.md](./docs/adr/003-rust-backend-stack.md)
- **Contracts shared with the web app**: [docs/adr/004-contracts-and-type-sharing.md](./docs/adr/004-contracts-and-type-sharing.md)
- **Migrations and seed**: [docs/adr/002-database-migrations-and-seed.md](./docs/adr/002-database-migrations-and-seed.md)
- **Authentication**: [docs/adr/005-authentication-with-rsauth.md](./docs/adr/005-authentication-with-rsauth.md)
- **Ledger**: [docs/adr/006-ledger-without-summaries.md](./docs/adr/006-ledger-without-summaries.md)
- **Secrets at rest**: [docs/adr/007-secrets-sealed-on-the-server.md](./docs/adr/007-secrets-sealed-on-the-server.md)
- **Environment variables**: [docs/env.md](./docs/env.md)
- **Data on the server**: [docs/server-data.md](./docs/server-data.md) (every stored field, and what encryption covers)
- **OpenAPI / Swagger**: [docs/openapi.md](./docs/openapi.md)
- [Deploy the API container](./docs/deployment-container.md) with PostgreSQL and a reverse proxy for TLS
- **Shared conventions** (what flows from this template to other repos, and how): [docs/template/README.md](https://github.com/atb00ker/template-rust-init/blob/main/docs/template/README.md)
- [Agent instructions](./CLAUDE.md) for local commands, hooks, path rules and the development working agreement

---

## License

[PolyForm Noncommercial License 1.0.0](./LICENSE). Noncommercial use, changes, and redistribution are allowed as long as the license terms and the `Required Notice` line travel with the code. Commercial use needs a separate license from the copyright holder.

See [BRANDING.md](BRANDING.md) for logo and icon reuse, including in forks.
