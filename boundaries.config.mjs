// Dependency boundaries between workspace crates, checked by `pnpm boundaries`
// (scripts/boundaries.mjs). Cargo already limits a crate to what its Cargo.toml lists; these
// rules stop the wrong entries from being added there.
//
// `from` is a crate name; `to` lists crates it must not depend on directly (normal or build
// dependencies; dev-dependencies are only compiled for tests and are not checked).
// `only` lists everything a crate may depend on, so a new dependency fails until it is approved.

/** @type {{ forbidden: { name: string, severity: "error" | "warn", comment: string, from: string, to?: string[], only?: string[], optional?: boolean }[] }} */
export default {
  forbidden: [
    {
      name: "core-approved-only",
      severity: "error",
      comment:
        "packages/core may depend on these crates only. Put IO, frameworks and SDKs behind a port in an adapter crate; only the owner approves a new one (DotMCP domain-driven-design skill)",
      from: "networthdb-core",
      only: ["async-trait", "jiff", "regex", "serde", "serde_json", "thiserror", "uuid"],
    },
    {
      name: "browser-ledger-approved-only",
      severity: "error",
      comment: "The browser ledger uses the core model without native storage or server adapters",
      from: "networthdb-browser-ledger",
      only: ["jiff", "networthdb-core", "serde", "serde_json", "uuid", "wasm-bindgen"],
    },
    {
      name: "native-no-apps",
      severity: "error",
      comment:
        "packages/native is shared by the Tauri apps: it must not depend on an app (apps/dca, apps/apk, apps/api)",
      from: "networthdb-native",
      to: ["networthdb-dca", "networthdb-apk", "networthdb-api", "networthdb-database"],
      optional: true,
    },
    {
      name: "core-no-infrastructure",
      severity: "error",
      comment:
        "packages/core must not depend on database, apps, contracts, or HTTP/database/logging implementations",
      from: "networthdb-core",
      to: [
        "networthdb-api",
        "networthdb-backup",
        "networthdb-cards",
        "networthdb-contracts",
        "networthdb-database",
        "networthdb-logger",
        "networthdb-mail",
        "networthdb-middleware",
        "networthdb-security",
        "networthdb-statements",
        "aes-gcm",
        "axum",
        "hyper",
        "rsauth",
        "sqlx",
        "tower",
        "tower-http",
        "tracing-subscriber",
        "utoipa",
      ],
    },
    {
      name: "routes-no-database",
      severity: "error",
      comment: "packages/routes runs on the server and in the apps: it must not know the storage",
      from: "networthdb-routes",
      to: ["networthdb-api", "networthdb-database", "networthdb-device", "sqlx"],
    },
    {
      name: "device-no-server",
      severity: "error",
      comment: "packages/device runs in the apps: it must not depend on the server or its database",
      from: "networthdb-device",
      to: ["networthdb-api", "networthdb-database", "networthdb-native", "sqlx"],
    },
    {
      name: "database-no-apps",
      severity: "error",
      comment: "packages/database must not depend on apps or HTTP crates",
      from: "networthdb-database",
      to: ["networthdb-api", "networthdb-middleware", "axum", "tower-http", "utoipa"],
    },
    {
      name: "security-no-infrastructure",
      severity: "error",
      comment: "packages/security only seals bytes: no HTTP, database, or apps",
      from: "networthdb-security",
      to: ["networthdb-api", "networthdb-database", "axum", "sqlx"],
    },
    {
      name: "backup-no-infrastructure",
      severity: "error",
      comment: "packages/backup only packs files: no HTTP, database, or apps",
      from: "networthdb-backup",
      to: ["networthdb-api", "networthdb-database", "axum", "hyper", "sqlx"],
    },
    {
      name: "cards-no-infrastructure",
      severity: "error",
      comment: "packages/cards only holds catalogs: no HTTP, database, or apps",
      from: "networthdb-cards",
      to: ["networthdb-api", "networthdb-database", "axum", "hyper", "sqlx"],
    },
    {
      name: "statements-no-infrastructure",
      severity: "error",
      comment: "packages/statements only reads bytes: no HTTP, database, or apps",
      from: "networthdb-statements",
      to: ["networthdb-api", "networthdb-database", "axum", "hyper", "sqlx"],
    },
    {
      name: "mail-no-infrastructure",
      severity: "error",
      comment: "packages/mail only finds mails: no HTTP, database, or apps",
      from: "networthdb-mail",
      to: ["networthdb-api", "networthdb-database", "axum", "hyper", "sqlx"],
    },
    {
      name: "mcp-no-server",
      severity: "error",
      comment: "apps/mcp is a client of the API: it must not depend on the server's crates",
      from: "networthdb-mcp",
      to: ["networthdb-api", "networthdb-core", "networthdb-database", "axum", "sqlx"],
    },
    {
      name: "middleware-no-database",
      severity: "error",
      comment: "packages/middleware must not depend on packages/database",
      from: "networthdb-middleware",
      to: ["networthdb-database", "sqlx"],
    },
    {
      name: "logger-no-database",
      severity: "error",
      comment: "packages/logger must not depend on packages/database",
      from: "networthdb-logger",
      to: ["networthdb-database", "sqlx"],
    },
    {
      name: "contracts-no-infrastructure",
      severity: "error",
      comment: "packages/contracts must stay transport-agnostic (no database, apps, axum, or sqlx)",
      from: "networthdb-contracts",
      to: ["networthdb-api", "networthdb-database", "axum", "sqlx"],
    },
  ],
};
