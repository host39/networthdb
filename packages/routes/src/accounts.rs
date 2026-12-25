use axum::extract::State;
use axum::http::StatusCode;
use axum::{Extension, Json};
use jiff::civil::Date;
use networthdb_contracts::{
    AccountDetails, AccountListItem, AccountType, CreateAccountRequest, DetailsResponse,
    ErrorResponse, ListResponse, SystemAccount, UpdateAccountRequest,
};
use networthdb_core::domains::accounts::entities::{self, Account, AccountDraft, AccountSecrets};
use networthdb_core::domains::accounts::services::{AccountListQuery, AccountSort, AccountStatus};
use networthdb_middleware::{Caller, HttpError, JsonBody, PathParams, ProgramCaller, QueryParams};
use serde::Deserialize;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::state::Books;
use crate::{details, list};

pub fn router() -> OpenApiRouter<Books> {
    OpenApiRouter::new()
        .routes(routes!(list_accounts, create_account))
        .routes(routes!(system_accounts))
        .routes(routes!(get_account, update_account, delete_account))
}

#[derive(Clone, Copy, Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
enum Status {
    #[default]
    Open,
    Closed,
    All,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
enum Sort {
    #[default]
    Label,
    AccountType,
    CurrentBalance,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, ToSchema)]
#[serde(rename_all = "camelCase")]
enum Direction {
    #[default]
    Asc,
    Desc,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(rename_all = "camelCase")]
struct AccountsQuery {
    today: Option<Date>,
    account_type: Option<AccountType>,
    #[serde(default)]
    status: Status,
    /// Matches the label or the bank.
    q: Option<String>,
    #[serde(default)]
    sort: Sort,
    #[serde(default)]
    direction: Direction,
}

#[utoipa::path(
    get,
    path = "/accounts",
    tag = "accounts",
    security(("bearerAuth" = [])),
    params(AccountsQuery),
    responses(
        (status = OK, description = "Instrument accounts with their balance today", body = ListResponse<AccountListItem>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn list_accounts(
    State(state): State<Books>,
    Caller(user): Caller,
    QueryParams(query): QueryParams<AccountsQuery>,
) -> Result<Json<ListResponse<AccountListItem>>, HttpError> {
    let today = state.today(query.today);
    let query = AccountListQuery {
        account_type: query.account_type.map(core_type),
        status: match query.status {
            Status::Open => AccountStatus::Open,
            Status::Closed => AccountStatus::Closed,
            Status::All => AccountStatus::All,
        },
        search: query.q,
        sort: match query.sort {
            Sort::Label => AccountSort::Label,
            Sort::AccountType => AccountSort::AccountType,
            Sort::CurrentBalance => AccountSort::CurrentBalance,
        },
        descending: query.direction == Direction::Desc,
    };
    let accounts = state.services.accounts.list(user, &query, today).await?;
    let items = accounts.into_iter().map(|item| AccountListItem {
        account: summary(&item.account),
        current_balance: item.current_balance,
    });
    Ok(list(items.collect()))
}

#[utoipa::path(
    get,
    path = "/accounts/system",
    tag = "accounts",
    security(("bearerAuth" = [])),
    responses(
        (status = OK, description = "The other sides of income and spending", body = ListResponse<SystemAccount>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn system_accounts(
    State(state): State<Books>,
    Caller(user): Caller,
) -> Result<Json<ListResponse<SystemAccount>>, HttpError> {
    let accounts = state.services.accounts.directory(user).await?;
    let items = entities::AccountType::SYSTEM
        .into_iter()
        .filter_map(|kind| accounts.system(kind))
        .map(|account| SystemAccount {
            id: account.id,
            label: account.label.clone(),
            account_type: contract_type(account.account_type),
        });
    Ok(list(items.collect()))
}

#[utoipa::path(
    post,
    path = "/accounts",
    tag = "accounts",
    security(("bearerAuth" = [])),
    request_body= CreateAccountRequest,
    responses(
        (status = CREATED, description = "Created", body = DetailsResponse<AccountDetails>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn create_account(
    State(state): State<Books>,
    Caller(user): Caller,
    program: Option<Extension<ProgramCaller>>,
    JsonBody(body): JsonBody<CreateAccountRequest>,
) -> Result<(StatusCode, Json<DetailsResponse<AccountDetails>>), HttpError> {
    let draft = AccountDraft {
        account_type: core_type(body.account_type),
        bank: body.bank,
        variant: body.variant,
        opening_date: body.opening_date,
        closing_date: body.closing_date,
        secrets: AccountSecrets {
            account_number: body.account_number,
            passwords: body.passwords,
            mail: body.mail.map(core_mail),
            statement: body.statement.map(core_text),
        },
    };
    let account = state.services.accounts.create(user, draft).await?;
    Ok((
        StatusCode::CREATED,
        details(full(account, program.is_none())),
    ))
}

#[utoipa::path(
    get,
    path = "/accounts/{accountId}",
    tag = "accounts",
    security(("bearerAuth" = [])),
    params(("accountId" = Uuid, Path)),
    responses(
        (status = OK, description = "The account with its passwords and matching rules", body = DetailsResponse<AccountDetails>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn get_account(
    State(state): State<Books>,
    Caller(user): Caller,
    program: Option<Extension<ProgramCaller>>,
    PathParams(id): PathParams<Uuid>,
) -> Result<Json<DetailsResponse<AccountDetails>>, HttpError> {
    let account = state.services.accounts.get(user, id).await?;
    Ok(details(full(account, program.is_none())))
}

#[utoipa::path(
    patch,
    path = "/accounts/{accountId}",
    tag = "accounts",
    security(("bearerAuth" = [])),
    params(("accountId" = Uuid, Path)),
    request_body= UpdateAccountRequest,
    responses(
        (status = OK, description = "Updated", body = DetailsResponse<AccountDetails>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn update_account(
    State(state): State<Books>,
    Caller(user): Caller,
    program: Option<Extension<ProgramCaller>>,
    PathParams(id): PathParams<Uuid>,
    JsonBody(body): JsonBody<UpdateAccountRequest>,
) -> Result<Json<DetailsResponse<AccountDetails>>, HttpError> {
    let change = |draft: &mut AccountDraft| {
        let secrets = &mut draft.secrets;
        set(&mut draft.account_type, body.account_type.map(core_type));
        set(&mut draft.bank, body.bank);
        set(&mut draft.variant, body.variant);
        set(&mut draft.opening_date, body.opening_date);
        set(&mut draft.closing_date, body.closing_date);
        set(&mut secrets.account_number, body.account_number);
        set(&mut secrets.passwords, body.passwords);
        set(&mut secrets.mail, body.mail.map(|mail| mail.map(core_mail)));
        set(
            &mut secrets.statement,
            body.statement.map(|rules| rules.map(core_text)),
        );
    };
    let account = state.services.accounts.update(user, id, change).await?;
    Ok(details(full(account, program.is_none())))
}

#[utoipa::path(
    delete,
    path = "/accounts/{accountId}",
    tag = "accounts",
    security(("bearerAuth" = [])),
    params(("accountId" = Uuid, Path)),
    responses(
        (status = NO_CONTENT, description = "Deleted with its transactions and statements"),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn delete_account(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<StatusCode, HttpError> {
    state.services.accounts.delete(user, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Replaces `field` when the request has a value for it.
pub(crate) fn set<T>(field: &mut T, value: Option<T>) {
    if let Some(value) = value {
        *field = value;
    }
}

fn summary(account: &Account) -> networthdb_contracts::Account {
    networthdb_contracts::Account {
        id: account.id,
        label: account.label.clone(),
        account_type: contract_type(account.account_type),
        bank: account.bank.clone(),
        variant: account.variant.clone(),
        opening_date: account.opening_date,
        closing_date: account.closing_date,
        account_number: account.secrets.account_number.clone(),
        has_passwords: !account.secrets.passwords.is_empty(),
        has_mail_settings: account.secrets.mail.is_some(),
        has_statement_rules: account.secrets.statement.is_some(),
    }
}

fn full(account: Account, show_passwords: bool) -> AccountDetails {
    AccountDetails {
        account: summary(&account),
        passwords: show_passwords.then_some(account.secrets.passwords),
        mail: account
            .secrets
            .mail
            .map(|rules| networthdb_contracts::MailRules {
                subjects: rules.subjects,
                body_contains: rules.body_contains,
                from_addresses: rules.from_addresses,
            }),
        statement: account
            .secrets
            .statement
            .map(|rules| networthdb_contracts::TextRules {
                text_contains: rules.text_contains,
                text_not_contains: rules.text_not_contains,
            }),
    }
}

fn core_mail(rules: networthdb_contracts::MailRules) -> entities::MailRules {
    entities::MailRules {
        subjects: rules.subjects,
        body_contains: rules.body_contains,
        from_addresses: rules.from_addresses,
    }
}

fn core_text(rules: networthdb_contracts::TextRules) -> entities::TextRules {
    entities::TextRules {
        text_contains: rules.text_contains,
        text_not_contains: rules.text_not_contains,
    }
}

macro_rules! account_types {
    ($($name:ident),+) => {
        pub(crate) fn contract_type(kind: entities::AccountType) -> AccountType {
            match kind { $(entities::AccountType::$name => AccountType::$name),+ }
        }

        fn core_type(kind: AccountType) -> entities::AccountType {
            match kind { $(AccountType::$name => entities::AccountType::$name),+ }
        }
    };
}

account_types!(
    Bank,
    CreditCard,
    Loan,
    Stocks,
    Bonds,
    MutualFunds,
    Unknown,
    Revenue,
    Expense,
    Tumbler
);
