//! Transport contracts: request and response DTOs shared by the API and the web app.
//!
//! - The API serializes these types and documents them in OpenAPI (`utoipa::ToSchema`).
//! - `cargo test -p networthdb-contracts` exports TypeScript bindings to `ts/generated/`, which the
//!   Zod schemas in `ts/index.ts` must satisfy. Run `make contracts` after changing a type.
//!
//! JSON fields are camelCase on the wire. This crate must not depend on core, database, or
//! HTTP framework crates.

pub mod accounts;
pub mod backup;
pub mod cards;
pub mod dashboard;
pub mod device;
pub mod encryption;
pub mod envelopes;
pub mod error;
pub mod health;
pub mod mail;
pub mod rules;
pub mod statements;
pub mod taxonomy;
pub mod transactions;

pub use crate::accounts::{
    Account, AccountDetails, AccountListItem, AccountType, CreateAccountRequest, MailRules,
    SystemAccount, TextRules, UpdateAccountRequest,
};
pub use crate::backup::{ExportBackupRequest, RestoredBackup};
pub use crate::cards::{
    BenefitCondition, BenefitConfidence, BenefitStatus, CardBenefit, CardCatalog, CardSource,
    CardSummary, CatalogKind, ComparedBenefit, ConditionKind, RewardKind,
};
pub use crate::dashboard::{
    AccountAmount, Bucket, Cashflow, Dashboard, NamedAmount, NetWorth, SeriesPoint, TypeAmount,
};
pub use crate::device::{
    ConnectRequest, DeviceEncryption, DeviceEncryptionState, DeviceProgram, DeviceStatus,
    NewKeyRequest, ProgramAccess, RecoveryKeyResponse, SetProgramRequest, UnlockRequest, UnlockWay,
    UnlockWayKind,
};
pub use crate::encryption::{
    EncryptionPhase, EncryptionStatus, PlainSources, SealedChange, SealedRecord,
    WriteSealedRequest, WrittenSealed,
};
pub use crate::envelopes::{DetailsResponse, ListResponse};
pub use crate::error::ErrorResponse;
pub use crate::health::{HealthResponse, ReadyResponse, RootResponse};
pub use crate::mail::{
    JobStatus, MailSource, MailSourceInput, MailSourceSettings, SaveMailSourceRequest, SyncJob,
    SyncReport,
};
pub use crate::rules::{
    ApplyReport, ApplyRulesRequest, CreateRuleGroupRequest, CreateRuleRequest, Rule, RuleGroup,
    RuleTest, TestRuleRequest, UpdateRuleGroupRequest, UpdateRuleRequest,
};
pub use crate::statements::{
    BalanceGap, BalanceStatus, CalendarYear, CoverageGap, CoverageSegment, MailedStatement,
    Statement, StatementFile, StatementOverview, SupportedBank, UploadOutcome, YearLayout,
};
pub use crate::taxonomy::{
    Category, CreateCategoryRequest, CreateTagRequest, RenameRequest, Tag, TaxonomyRef,
};
pub use crate::transactions::{
    Balance, BatchTransactionsRequest, DeleteTransactionsRequest, DeletedTransactions,
    RangeSummary, Transaction, TransactionImport, TransactionInput, TransactionParty,
    TransactionUpdate, UpdateTransactionsRequest, UpdatedTransactions,
};

use serde::{Deserialize, Deserializer};

/// Reads a field that is present, so `null` (clear it) differs from a missing field (keep it).
fn nullable<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::deserialize(deserializer).map(Some)
}
