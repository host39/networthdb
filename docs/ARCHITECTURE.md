# NetworthDB Architecture

## Financial model

Use a double-entry-style transfer model between two distinct financial accounts. Store positive minor-unit integers, explicit currencies and calendar dates. Category and tag metadata and ordered rules are separate from the transfer entries. Derive balances and financial views from accounts and their events, without independent stored summaries that can drift. Validate all referenced identifiers inside the owner's book.

## Applications and storage

Deploy a Rust API and PostgreSQL with the React browser client. RSAuth owns identity and session checks. The account-scoped ledger services own invariants and query behavior. Linux and Android shells expose the native device path. Current end-to-end-encrypted books use a native client to hold plaintext and keys. Maintain sealed records, durable ordered revisions and expected-revision writes. Handle conflict, account key replacement, offline queueing and restore explicitly. An experimental browser ledger is distinct from verified encrypted book coverage.

## Ingestion and other entry points

Statement ingestion tracks the uploaded original, detected issuer/format, covered period, parsing state and imported rows; the owner reviews uncertain results and replaces prior batches deliberately. CSV imports have their own removable batch identity. Mail retrieval requires a configured source and creates reviewable candidates. Keep the service responsible for secrets and job ownership and check work against the owning account before making a ledger change. Isolate card-benefit reference catalogs from personal records. Provide per-book backup and validated replacement and scope optional stdio MCP reads and writes to the authenticated account and grant.
