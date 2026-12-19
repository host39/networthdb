# NetworthDB

Before starting a substantial task, check the current [DotMCP development working agreement](https://github.com/atb00ker/dotmcp/blob/main/development/CLAUDE.md) and its linked rules and skills on the default branch. Follow the guidance relevant to the task alongside the user’s latest instructions and this repository’s instructions. If DotMCP is unavailable, use the owner’s reviewed brief and local guidance, and report the access limitation.

Rules for AI assistants working in this repository. For human setup, see [docs/DEV.md](docs/DEV.md). For architectural decisions, see [docs/adr/](docs/adr/README.md).

## Documentation Map

| Need | Read |
| --- | --- |
| Local setup, package map, make targets | [docs/DEV.md](docs/DEV.md) |
| Environment variable names and defaults | [docs/ENVIRONMENT.md](docs/ENVIRONMENT.md) |
| Architecture decisions | [docs/adr/README.md](docs/adr/README.md) |
| Statement pipeline and worker pool | [src/packages/statements/README.md](src/packages/statements/README.md) |
| Core domain bounded contexts | [src/packages/core/src/domains/README.md](src/packages/core/src/domains/README.md) |
| Dependency boundaries | [dependency-cruiser.config.mjs](dependency-cruiser.config.mjs) |

## Commands

Run these yourself from the repo root to verify work (pre-allowed in `.claude/settings.json`):

| Command | Checks |
| ------- | ------ |
| `bun run type-check` | TypeScript across workspaces |
| `bun run test` | Workspace unit and route tests |
| `bun x biome check .` | Lint and format (`bun run format` to fix) |
| `bun x markdownlint **/*.md` | Markdown lint |
| `bun run validate:card-catalog` | Credit card catalogs |
| `bun x depcruise src/packages src/apps --config dependency-cruiser.config.mjs` | Layer boundaries |
| `bash src/scripts/tests/bruno.sh` | Bruno API tests (needs the test API on port **8001**) |

Run the relevant checks before considering work done. If a check needs infrastructure that is not running, say so instead of skipping it silently.

**User-only** (these start Docker, run migrations, or delete data): give the user the command instead of running it.

| Command | Purpose |
| ------- | ------- |
| `make setup` | Env files, install, Postgres, migrate |
| `make dev` | Local API, web, and Copilot HTTP watch |
| `make check` | Full verification (runs `setup` first) |
| `make migrations name=<name>` | Generate Drizzle migrations from schema |
| `make clean` | Remove deps, caches, Docker volumes |

## Architecture (Where to Look)

| Concern | Location |
| ------- | -------- |
| Domain rules and ports | `src/packages/core/` |
| Persistence and schema | `src/packages/database/` |
| Auth crypto wiring | `src/packages/auth/` |
| Server NWENC1 (tier-2 blobs) | `src/packages/encryption/` |
| Statement compute | `src/packages/statements/` |
| Composition root | `src/packages/bootstrap/` |
| HTTP cross-cutting | `src/packages/middleware/` |
| Structured logging | `src/packages/logger/` |
| Email delivery | `src/packages/notifications/` |
| HTTP API | `src/apps/api/` |
| Web UI | `src/apps/web/` |
| MCP server package | `src/packages/mcp/` |
| MCP host (stdio default; optional HTTP) | `src/apps/copilot/` |
| Shared API types/paths | `src/packages/platform/` |

Package map and exports: [docs/DEV.md](docs/DEV.md) and each package's `package.json` / `index.ts`.

## Non-Negotiables

- Domain logic in `@ndb/core`; Drizzle adapters in `@ndb/database` — no domain logic in repositories.
- Apps call `loadApiRuntime()` from `@ndb/bootstrap`; do not wire services in route handlers.
- **Copilot** must never call `loadApiRuntime()`. It keeps a `SessionStore` (stdio login or HTTP `Authorization: Bearer`) and calls the HTTP API through that store (`getJson`, `requestJson`, and related methods on `SessionStore`), not in-process domain services.
- Copilot opens a read-only Postgres pool via `parseReadonlyDbEnv()` from `@ndb/database/env`, `dbPoolConfig()` from `@ndb/database/config`, and `createReadonlySqlExecutor()` from `@ndb/database/readonly` — not from `@ndb/database` root.
- HTTP transport lives in [`src/apps/copilot/src/mcp-http.ts`](src/apps/copilot/src/mcp-http.ts) using `@ndb/mcp` `createMcpHttpHandler`.
- Public `@ndb/mcp` exports are only: `assembleMcpCatalog`, `createMcpHttpHandler`, `createMcpServer`, `SessionStore`.
- MCP layout and resources: [docs/adr/010-mcp-copilot.md](docs/adr/010-mcp-copilot.md).
- Use `createLogger()` from `@ndb/logger`; no `console.*` in application code except [`src/apps/web/src/logging.ts`](src/apps/web/src/logging.ts).
- HTTP cross-cutting concerns in `@ndb/middleware` (`corsMiddleware`, `errorHandler`, `logMiddleware`, session auth).
- Classify new sensitive fields per [ADR-004](docs/adr/004-data-encryption-policy.md).
- Dev uses `src/apps/api/.env` (port **8000**); tests use committed `.env.tests` (port **8001**).

## AI Tooling

NetworthDB targets **Claude Code**. Agent guidance lives in this file and under [`.claude/`](.claude/).

| Kind | Location |
| ---- | -------- |
| Project rules | [`.claude/rules/`](.claude/rules/) — auto-loaded; path-scoped via `paths` frontmatter |
| Skills | [`.claude/skills/`](.claude/skills/) — `/add-domain`, `/architecture`, `/api-response-patterns`, `/bruno-tests`, `/dotted-error-messages`, `/update-credit-card-benefits` |
| Permissions | [`.claude/settings.json`](.claude/settings.json) — checks pre-allowed; migrations folder denied for edits; infra commands ask first |
| Hooks | [`.claude/hooks/deny-migration-edits.py`](.claude/hooks/deny-migration-edits.py) — blocks migration edits and generation commands |
| MCP | [`.mcp.json`](.mcp.json) — `NetworthDB` copilot over stdio |
| Dependency boundaries | [dependency-cruiser.config.mjs](dependency-cruiser.config.mjs) |

Use skills when adding domains, API routes, Bruno tests, or reviewing layer boundaries. Dotted keys are for **logs and infra throws** only; `DomainError` messages stay human-readable (see `dotted-error-messages` skill).

Personal preferences (code quality standard, naming) may also come from the developer's user-level `~/.claude/CLAUDE.md`; the project rules below win where they are more specific.

## Project Rules

| Rule | Topic |
| ---- | ----- |
| `import-paths` | Alias imports; no relative `./` or `../` |
| `naming` | Short names; no `From` / `Of` in function names |
| `no-migration-edits` | Do not edit generated migration SQL |
| `postgres-column-alignment` | Drizzle column order for row alignment |
| `markdown-title-case` | Title case for Markdown headings |
| `structured-logging` | Dot keys for logger and infra errors |
| `document-titles` | `NetworthDB \| <Action>` via `PageTitle` |
| `shared-css-styles` | Shared Tailwind in `base.css`, not TS exports |
| `parallel-db-reads` | Parallel SELECTs outside transactions |

## References

- [docs/DEV.md](docs/DEV.md) — setup, package map, make targets
- [docs/ENVIRONMENT.md](docs/ENVIRONMENT.md) — environment variables
- [docs/adr/001-domain-driven-design.md](docs/adr/001-domain-driven-design.md) — DDD layout
- [docs/adr/004-data-encryption-policy.md](docs/adr/004-data-encryption-policy.md) — encryption tiers
- [docs/adr/005-database-migrations-and-local-seed.md](docs/adr/005-database-migrations-and-local-seed.md) — migrations and seed policy
- [src/packages/statements/README.md](src/packages/statements/README.md) — statement pipeline and worker pool
