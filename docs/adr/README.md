# Architecture Decision Records

This directory captures significant technical decisions for the project. Each ADR records **why** a choice was made, not how it is implemented today.

To add a new ADR:

1. Copy `000-template.md` to a new file with the next number in sequence (for example `006-my-decision.md`).
2. Fill in the sections and set the status.
3. Update the status of any ADRs this one supersedes.

## Index

- [001 - Domain-Driven Design and Clean Architecture](./001-domain-driven-design.md)
- [002 - Database Migrations and Local Seed](./002-database-migrations-and-seed.md)
- [003 - Rust Backend Stack](./003-rust-backend-stack.md)
- [004 - Contracts and Type Sharing](./004-contracts-and-type-sharing.md)
- [005 - Authentication With rsauth](./005-authentication-with-rsauth.md)
- [006 - Ledger Without Summary Tables](./006-ledger-without-summaries.md)
- [007 - Secrets Sealed on the Server](./007-secrets-sealed-on-the-server.md)
- [008 - Import From the Node App](./008-import-from-the-node-app.md)
- [009 - Reading Bank Statements](./009-reading-bank-statements.md)
- [010 - Card Benefit Catalogs](./010-card-benefit-catalogs.md)
- [011 - Statements From Mail](./011-statements-from-mail.md)
- [012 - Backup Archive](./012-backup-archive.md)
- [013 - MCP Server](./013-mcp-server.md)
- [014 - Linux and Android Apps](./014-linux-and-android-apps.md)
