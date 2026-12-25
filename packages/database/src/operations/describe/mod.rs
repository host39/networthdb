//! Registry of application tables and what the `readonly` role may read from them.
//!
//! Register each table as domains are added so readonly grants stay in sync. `migrate` revokes
//! `SELECT` on every table, then grants it back only for tables listed here.

/// A column the readonly role must not read, with the reason (for example a secret or token).
#[derive(Clone, Copy, Debug)]
pub struct OmittedColumn {
    pub name: &'static str,
    pub reason: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct TableDoc {
    pub name: &'static str,
    pub summary: &'static str,
    pub omitted_columns: &'static [OmittedColumn],
}

const SEALED: &str = "sealed with SECRET_KEY";

pub const SCHEMA_TABLES: &[TableDoc] = &[
    TableDoc {
        name: "accounts",
        summary: "Instrument accounts, and the four system accounts of every owner",
        omitted_columns: &[OmittedColumn {
            name: "secrets",
            reason: SEALED,
        }],
    },
    TableDoc {
        name: "categories",
        summary: "Categories and, with a parent, subcategories",
        omitted_columns: &[],
    },
    TableDoc {
        name: "tags",
        summary: "Tags of transactions",
        omitted_columns: &[],
    },
    TableDoc {
        name: "transaction_imports",
        summary: "Batches of transactions that are replaced or deleted as one",
        omitted_columns: &[],
    },
    TableDoc {
        name: "transactions",
        summary: "Money from a source account to a destination account, in minor units",
        omitted_columns: &[],
    },
    TableDoc {
        name: "transaction_tags",
        summary: "Which transaction has which tag",
        omitted_columns: &[],
    },
    TableDoc {
        name: "rule_groups",
        summary: "Groups of rules, in the order they run",
        omitted_columns: &[],
    },
    TableDoc {
        name: "rules",
        summary: "Conditions and actions that change transactions",
        omitted_columns: &[],
    },
    TableDoc {
        name: "statements",
        summary: "Periods of an account with their balances",
        omitted_columns: &[],
    },
    TableDoc {
        name: "statement_files",
        summary: "Files of a statement",
        omitted_columns: &[OmittedColumn {
            name: "content",
            reason: SEALED,
        }],
    },
    TableDoc {
        name: "statement_mail",
        summary: "Mail attachments awaiting statement review",
        omitted_columns: &[
            OmittedColumn {
                name: "info",
                reason: SEALED,
            },
            OmittedColumn {
                name: "content",
                reason: SEALED,
            },
            OmittedColumn {
                name: "digest",
                reason: "A fingerprint of a private attachment",
            },
        ],
    },
    TableDoc {
        name: "mail_sources",
        summary: "Mailboxes with statements",
        omitted_columns: &[OmittedColumn {
            name: "settings",
            reason: SEALED,
        }],
    },
    TableDoc {
        name: "sync_jobs",
        summary: "Fetching the statements of an account from mail: progress and results",
        omitted_columns: &[],
    },
    TableDoc {
        name: "client_settings",
        summary: "Settings of the client apps",
        omitted_columns: &[],
    },
];
