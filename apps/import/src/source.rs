//! Reads the database of the Node version, in one read-only transaction.

use jiff::civil::Date;
use jiff_sqlx::{Date as SqlDate, Timestamp};
use networthdb_core::domains::accounts::entities::{Account, AccountSecrets};
use networthdb_core::domains::ledger::entities::{
    Transaction, TransactionImport, TransactionInput,
};
use networthdb_core::domains::rules::entities::{
    Condition, Rule, RuleGroup, RuleGroupInput, RuleInput, parse_actions,
};
use networthdb_core::domains::taxonomy::entities::{Category, Tag};
use networthdb_core::{BoxError, DomainResult, UserId};
use serde_json::{Map, Value};
use sqlx::postgres::PgConnectOptions;
use sqlx::types::Json;
use sqlx::{Connection, FromRow, PgConnection, Postgres, Transaction as SqlTransaction};
use uuid::Uuid;

use crate::crypto::{OldKey, is_sealed, is_sealed_by_browser};

const E2EE_SETTING: &str = "e2ee";

pub async fn connect(options: PgConnectOptions) -> Result<PgConnection, BoxError> {
    let options = options.options([("default_transaction_read_only", "on")]);
    Ok(PgConnection::connect_with(&options).await?)
}

/// One state of the source, whatever is written to it meanwhile.
pub struct Source<'c> {
    snapshot: SqlTransaction<'c, Postgres>,
    key: Option<OldKey>,
}

#[derive(FromRow)]
pub struct OldUser {
    pub id: Uuid,
    pub username: String,
    pub role: String,
    display_name: Option<String>,
    encryption_secret: Option<Vec<u8>>,
    client_settings: Option<Json<Map<String, Value>>>,
}

/// Everything of one user except the statements, owned by the account of this version.
pub struct Books {
    pub accounts: Vec<Account>,
    pub categories: Vec<Category>,
    pub tags: Vec<Tag>,
    pub imports: Vec<TransactionImport>,
    pub transactions: Vec<Transaction>,
    pub rule_groups: Vec<RuleGroup>,
    pub rules: Vec<Rule>,
    pub settings: Option<Map<String, Value>>,
    /// What the Node version computed for the end of each month.
    pub month_ends: Vec<MonthEnd>,
}

#[derive(FromRow)]
pub struct MonthEnd {
    pub account_id: Uuid,
    period_end: SqlDate,
    pub amount_closing: i64,
}

#[derive(FromRow)]
struct AccountRow {
    created_at: Timestamp,
    updated_at: Timestamp,
    opening_date: SqlDate,
    closing_date: Option<SqlDate>,
    id: Uuid,
    account_type: String,
    bank: String,
    variant: Option<String>,
    label: String,
    account_number: String,
    secrets: Option<Vec<u8>>,
}

#[derive(FromRow)]
struct NamedRow {
    created_at: Timestamp,
    updated_at: Timestamp,
    id: Uuid,
    parent_id: Option<Uuid>,
    name: String,
}

#[derive(FromRow)]
struct ImportRow {
    created_at: Timestamp,
    id: Uuid,
    account_id: Uuid,
}

#[derive(FromRow)]
struct TransactionRow {
    created_at: Timestamp,
    updated_at: Timestamp,
    amount: i64,
    date: SqlDate,
    id: Uuid,
    source_account_id: Uuid,
    destination_account_id: Uuid,
    category_id: Option<Uuid>,
    subcategory_id: Option<Uuid>,
    import_id: Option<Uuid>,
    description: String,
    ref_no: Option<String>,
    tag_ids: Vec<Uuid>,
}

#[derive(FromRow)]
struct GroupRow {
    created_at: Timestamp,
    updated_at: Timestamp,
    sort_order: i32,
    id: Uuid,
    active: bool,
    title: String,
    description: Option<String>,
}

#[derive(FromRow)]
struct RuleRow {
    created_at: Timestamp,
    updated_at: Timestamp,
    sort_order: i32,
    id: Uuid,
    group_id: Uuid,
    active: bool,
    stop_processing: bool,
    run_on_create: bool,
    title: String,
    description: Option<String>,
    triggers: Value,
    actions: Value,
}

impl MonthEnd {
    pub fn date(&self) -> Date {
        self.period_end.to_jiff()
    }
}

impl OldUser {
    /// The name in the clear, or `None` when there is none or the browser sealed it.
    pub fn display_name(&self) -> Option<&str> {
        let name = self.display_name.as_deref()?.trim();
        (!name.is_empty() && !is_sealed_by_browser(name)).then_some(name)
    }

    /// The setting of the browser encryption means nothing here.
    fn settings(&self) -> Option<Map<String, Value>> {
        let mut settings = self.client_settings.as_ref()?.0.clone();
        settings.remove(E2EE_SETTING);
        (!settings.is_empty()).then_some(settings)
    }
}

impl<'c> Source<'c> {
    pub async fn open(
        connection: &'c mut PgConnection,
        key: Option<OldKey>,
    ) -> Result<Self, BoxError> {
        let snapshot = connection
            .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .await?;
        Ok(Self { snapshot, key })
    }

    pub async fn users(&mut self) -> Result<Vec<OldUser>, BoxError> {
        let users = sqlx::query_as(
            "SELECT id, username, role::text AS role, display_name, encryption_secret,
               client_settings
             FROM users ORDER BY created_at, id",
        );
        Ok(users.fetch_all(&mut *self.snapshot).await?)
    }

    /// `None` when the Node version ran without encryption.
    pub fn data_key(&self, user: &OldUser) -> Result<Option<OldKey>, BoxError> {
        match (&user.encryption_secret, &self.key) {
            (None, _) => Ok(None),
            (Some(sealed), Some(key)) => Ok(Some(key.data_key(sealed)?)),
            (Some(_), None) => Err("The source is encrypted: set SOURCE_SECRET.".into()),
        }
    }

    /// Adds to `notes` what cannot be carried over.
    pub async fn books(
        &mut self,
        user: &OldUser,
        owner: UserId,
        key: Option<&OldKey>,
        notes: &mut Vec<String>,
    ) -> Result<Books, BoxError> {
        Ok(Books {
            accounts: self.accounts(user.id, owner, key, notes).await?,
            categories: self.categories(user.id, owner).await?,
            tags: self.tags(user.id, owner).await?,
            imports: self.imports(user.id, owner).await?,
            transactions: self.transactions(user.id, owner).await?,
            rule_groups: self.rule_groups(user.id, owner).await?,
            rules: self.rules(user.id, owner, notes).await?,
            settings: user.settings(),
            month_ends: self.month_ends(user.id).await?,
        })
    }

    async fn accounts(
        &mut self,
        user: Uuid,
        owner: UserId,
        key: Option<&OldKey>,
        notes: &mut Vec<String>,
    ) -> Result<Vec<Account>, BoxError> {
        let rows: Vec<AccountRow> = sqlx::query_as(
            "SELECT created_at AT TIME ZONE 'UTC' AS created_at,
               updated_at AT TIME ZONE 'UTC' AS updated_at, opening_date, closing_date, id,
               account_type::text AS account_type, bank, variant, label, account_number, secrets
             FROM accounts WHERE user_id = $1 ORDER BY id",
        )
        .bind(user)
        .fetch_all(&mut *self.snapshot)
        .await?;
        rows.into_iter()
            .map(|row| {
                let mut secrets = match &row.secrets {
                    None => AccountSecrets::default(),
                    Some(sealed) => serde_json::from_slice(&open(key, sealed)?)?,
                };
                if is_sealed_by_browser(&row.account_number) {
                    notes.push(format!(
                        "account {}: its number is sealed by the browser and was left empty",
                        row.id
                    ));
                } else {
                    secrets.account_number = row.account_number;
                }
                Ok(Account {
                    id: row.id,
                    user_id: owner,
                    account_type: row.account_type.parse()?,
                    bank: row.bank,
                    variant: row.variant,
                    label: row.label,
                    opening_date: row.opening_date.to_jiff(),
                    closing_date: row.closing_date.map(SqlDate::to_jiff),
                    secrets,
                    created_at: row.created_at.to_jiff(),
                    updated_at: row.updated_at.to_jiff(),
                })
            })
            .collect()
    }

    /// Parents come before their children.
    async fn categories(&mut self, user: Uuid, owner: UserId) -> Result<Vec<Category>, BoxError> {
        let rows: Vec<NamedRow> = sqlx::query_as(
            "SELECT created_at AT TIME ZONE 'UTC' AS created_at,
               updated_at AT TIME ZONE 'UTC' AS updated_at, id, parent_id, name
             FROM transaction_categories WHERE user_id = $1 ORDER BY parent_id NULLS FIRST, id",
        )
        .bind(user)
        .fetch_all(&mut *self.snapshot)
        .await?;
        let categories = rows.into_iter().map(|row| Category {
            id: row.id,
            user_id: owner,
            parent_id: row.parent_id,
            name: row.name,
            created_at: row.created_at.to_jiff(),
            updated_at: row.updated_at.to_jiff(),
        });
        Ok(categories.collect())
    }

    async fn tags(&mut self, user: Uuid, owner: UserId) -> Result<Vec<Tag>, BoxError> {
        let rows: Vec<NamedRow> = sqlx::query_as(
            "SELECT created_at AT TIME ZONE 'UTC' AS created_at,
               updated_at AT TIME ZONE 'UTC' AS updated_at, id, NULL::uuid AS parent_id, name
             FROM transaction_tags WHERE user_id = $1 ORDER BY id",
        )
        .bind(user)
        .fetch_all(&mut *self.snapshot)
        .await?;
        let tags = rows.into_iter().map(|row| Tag {
            id: row.id,
            user_id: owner,
            name: row.name,
            created_at: row.created_at.to_jiff(),
            updated_at: row.updated_at.to_jiff(),
        });
        Ok(tags.collect())
    }

    async fn imports(
        &mut self,
        user: Uuid,
        owner: UserId,
    ) -> Result<Vec<TransactionImport>, BoxError> {
        let rows: Vec<ImportRow> = sqlx::query_as(
            "SELECT created_at AT TIME ZONE 'UTC' AS created_at, id, account_id
             FROM transaction_imports WHERE user_id = $1 ORDER BY id",
        )
        .bind(user)
        .fetch_all(&mut *self.snapshot)
        .await?;
        let imports = rows.into_iter().map(|row| TransactionImport {
            id: row.id,
            user_id: owner,
            account_id: row.account_id,
            created_at: row.created_at.to_jiff(),
        });
        Ok(imports.collect())
    }

    async fn transactions(
        &mut self,
        user: Uuid,
        owner: UserId,
    ) -> Result<Vec<Transaction>, BoxError> {
        let rows: Vec<TransactionRow> = sqlx::query_as(
            "SELECT created_at AT TIME ZONE 'UTC' AS created_at,
               updated_at AT TIME ZONE 'UTC' AS updated_at, amount, date, id, source_account_id,
               destination_account_id, category_id, subcategory_id, import_id, description, ref_no,
               ARRAY(SELECT tag_id FROM transaction_tag_assignments
                     WHERE transaction_id = transactions.id ORDER BY tag_id) AS tag_ids
             FROM transactions WHERE user_id = $1 ORDER BY id",
        )
        .bind(user)
        .fetch_all(&mut *self.snapshot)
        .await?;
        let transactions = rows.into_iter().map(|row| Transaction {
            id: row.id,
            user_id: owner,
            values: TransactionInput {
                date: row.date.to_jiff(),
                amount: row.amount,
                source_account_id: row.source_account_id,
                destination_account_id: row.destination_account_id,
                description: row.description,
                ref_no: row.ref_no,
                category_id: row.category_id,
                subcategory_id: row.subcategory_id,
                tag_ids: row.tag_ids,
            },
            import_id: row.import_id,
            created_at: row.created_at.to_jiff(),
            updated_at: row.updated_at.to_jiff(),
        });
        Ok(transactions.collect())
    }

    async fn rule_groups(&mut self, user: Uuid, owner: UserId) -> Result<Vec<RuleGroup>, BoxError> {
        let rows: Vec<GroupRow> = sqlx::query_as(
            "SELECT created_at AT TIME ZONE 'UTC' AS created_at,
               updated_at AT TIME ZONE 'UTC' AS updated_at, sort_order, id, active, title,
               description
             FROM transaction_rule_groups WHERE user_id = $1 ORDER BY id",
        )
        .bind(user)
        .fetch_all(&mut *self.snapshot)
        .await?;
        let groups = rows.into_iter().map(|row| RuleGroup {
            id: row.id,
            user_id: owner,
            values: RuleGroupInput {
                title: row.title,
                description: row.description,
                sort_order: row.sort_order,
                active: row.active,
            },
            created_at: row.created_at.to_jiff(),
            updated_at: row.updated_at.to_jiff(),
        });
        Ok(groups.collect())
    }

    /// A rule that this version cannot run is left out, such as one whose regular expression looks
    /// ahead.
    async fn rules(
        &mut self,
        user: Uuid,
        owner: UserId,
        notes: &mut Vec<String>,
    ) -> Result<Vec<Rule>, BoxError> {
        let rows: Vec<RuleRow> = sqlx::query_as(
            "SELECT created_at AT TIME ZONE 'UTC' AS created_at,
               updated_at AT TIME ZONE 'UTC' AS updated_at, sort_order, id, group_id, active,
               stop_processing, run_on_create, title, description, triggers, actions
             FROM transaction_rules WHERE user_id = $1 ORDER BY id",
        )
        .bind(user)
        .fetch_all(&mut *self.snapshot)
        .await?;
        let mut rules = Vec::with_capacity(rows.len());
        for row in rows {
            let id = row.id;
            match row.rule(owner) {
                Ok(rule) => rules.push(rule),
                Err(error) => notes.push(format!("rule {id} was left out: {error}")),
            }
        }
        Ok(rules)
    }

    async fn month_ends(&mut self, user: Uuid) -> Result<Vec<MonthEnd>, BoxError> {
        let rows = sqlx::query_as(
            "SELECT account_id, period_end, amount_closing FROM transactions_monthly_summary
             WHERE user_id = $1 ORDER BY period_end, account_id",
        );
        Ok(rows.bind(user).fetch_all(&mut *self.snapshot).await?)
    }
}

impl RuleRow {
    fn rule(self, owner: UserId) -> DomainResult<Rule> {
        Ok(Rule {
            id: self.id,
            user_id: owner,
            group_id: self.group_id,
            values: RuleInput {
                title: self.title,
                description: self.description,
                sort_order: self.sort_order,
                active: self.active,
                stop_processing: self.stop_processing,
                run_on_create: self.run_on_create,
                when: Condition::parse(&self.triggers)?,
                actions: parse_actions(&self.actions)?,
            },
            created_at: self.created_at.to_jiff(),
            updated_at: self.updated_at.to_jiff(),
        })
    }
}

/// Without encryption the Node version stored values as they are.
pub fn open(key: Option<&OldKey>, value: &[u8]) -> Result<Vec<u8>, BoxError> {
    match key {
        Some(key) => key.open(value),
        None if is_sealed(value) => Err("The source is encrypted: set SOURCE_SECRET.".into()),
        None => Ok(value.to_vec()),
    }
}
