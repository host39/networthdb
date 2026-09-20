---
paths:
  - "src/packages/database/drizzle/migrations/**"
---
# Drizzle Migrations (Read-Only for AI)

Never create, modify, or delete files under `src/packages/database/drizzle/migrations/` or `migrations/meta/`. That folder is **read-only** for AI assistants.

## Workflow

1. Edit Drizzle schema in `src/packages/database/src/schema/` (follow the `postgres-column-alignment` rule for column order).
2. Implement repository changes in `src/packages/database/src/repositories/` if needed.
3. **Stop** — tell the developer to review the schema changes.
4. The developer runs `make migrations name=<name>` and `bun run --filter @ndb/database migrate` manually.

## Allowed

- **Read** migration files to understand the current database shape.
- Edit `src/packages/database/drizzle/seed/` (local seed is separate from migrations).

## Not Allowed

- Writing SQL under `src/packages/database/drizzle/migrations/`
- Updating `src/packages/database/drizzle/migrations/meta/` (`_journal.json`, snapshots)
- Running `make migrations`, `drizzle-kit generate`, or equivalent generation commands from the agent

See [docs/DEV.md](../../docs/DEV.md) for setup commands.
