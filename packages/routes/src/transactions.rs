use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use jiff::civil::Date;
use networthdb_contracts::{
    Balance, BatchTransactionsRequest, DeleteTransactionsRequest, DeletedTransactions,
    DetailsResponse, ErrorResponse, ListResponse, RangeSummary, TaxonomyRef, Transaction,
    TransactionImport, TransactionInput, TransactionParty, UpdateTransactionsRequest,
    UpdatedTransactions,
};
use networthdb_core::domains::accounts::services::AccountDirectory;
use networthdb_core::domains::ledger::entities;
use networthdb_core::domains::ledger::repositories::TransactionFilter;
use networthdb_core::domains::taxonomy::services::TaxonomyDirectory;
use networthdb_core::shared::dates::DateRange;
use networthdb_core::{DomainError, DomainResult, PaginationOptions, UserId};
use networthdb_middleware::{Caller, HttpError, JsonBody, PathParams, QueryParams};
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::accounts::contract_type;
use crate::details;
use crate::state::Books;

const DEFAULT_LIMIT: u32 = 100;
const MAX_LIMIT: u32 = 10_000;

pub fn router() -> OpenApiRouter<Books> {
    OpenApiRouter::new()
        .routes(routes!(list_all_transactions))
        .routes(routes!(list_transactions, create_transaction))
        .routes(routes!(create_batch, update_batch))
        .routes(routes!(delete_batch))
        .routes(routes!(range_summary))
        .routes(routes!(balance_on))
        .routes(routes!(update_transaction, delete_transaction))
        .routes(routes!(create_import))
        .routes(routes!(delete_import))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(rename_all = "camelCase")]
struct TransactionsQuery {
    /// With `to`.
    from: Option<Date>,
    to: Option<Date>,
    today: Option<Date>,
    /// Part of the description.
    word: Option<String>,
    category_id: Option<Uuid>,
    subcategory_id: Option<Uuid>,
    tag_id: Option<Uuid>,
    source_account_id: Option<Uuid>,
    destination_account_id: Option<Uuid>,
    /// The account on either side.
    counterpart_account_id: Option<Uuid>,
    /// `true` for spending without a category.
    #[serde(default)]
    uncategorized_spend: bool,
    amount_min: Option<i64>,
    amount_max: Option<i64>,
    /// 100 when missing, 10000 at most. The summary has no pages.
    limit: Option<u32>,
    offset: Option<u32>,
}

impl TransactionsQuery {
    fn page(&self) -> DomainResult<PaginationOptions> {
        let limit = self.limit.unwrap_or(DEFAULT_LIMIT);
        if !(1..=MAX_LIMIT).contains(&limit) {
            return Err(DomainError::validation("Limit is invalid.")
                .with_field("limit")
                .with_context("max", MAX_LIMIT));
        }
        Ok(PaginationOptions {
            limit,
            offset: self.offset.unwrap_or(0),
        })
    }

    fn filter(self) -> DomainResult<TransactionFilter> {
        if let (Some(min), Some(max)) = (self.amount_min, self.amount_max)
            && min > max
        {
            return Err(DomainError::validation(
                "Minimum amount must be less than or equal to maximum amount.",
            ));
        }
        Ok(TransactionFilter {
            account_id: None,
            range: DateRange::optional(self.from, self.to)?,
            word: self.word,
            category_id: self.category_id,
            subcategory_id: self.subcategory_id,
            tag_id: self.tag_id,
            source_account_id: self.source_account_id,
            destination_account_id: self.destination_account_id,
            counterpart_account_id: self.counterpart_account_id,
            uncategorized_spend: self.uncategorized_spend,
            amount_min: self.amount_min,
            amount_max: self.amount_max,
        })
    }
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct BalanceQuery {
    on: Date,
}

#[utoipa::path(
    get,
    path = "/transactions",
    tag = "transactions",
    security(("bearerAuth" = [])),
    params(TransactionsQuery),
    responses(
        (status = OK, description = "Transactions of every account, latest first", body = ListResponse<Transaction>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn list_all_transactions(
    State(state): State<Books>,
    Caller(user): Caller,
    QueryParams(query): QueryParams<TransactionsQuery>,
) -> Result<Json<ListResponse<Transaction>>, HttpError> {
    let page = query.page()?;
    let ledger = &state.services.ledger;
    let result = ledger.list_all(user, query.filter()?, page).await?;
    Ok(Json(ListResponse {
        items: contracts(&state, user, result.items).await?,
        total: result.total,
    }))
}

#[utoipa::path(
    get,
    path = "/accounts/{accountId}/transactions",
    tag = "transactions",
    security(("bearerAuth" = [])),
    params(("accountId" = Uuid, Path), TransactionsQuery),
    responses(
        (status = OK, description = "Transactions of the account, latest first", body = ListResponse<Transaction>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn list_transactions(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams(account): PathParams<Uuid>,
    QueryParams(query): QueryParams<TransactionsQuery>,
) -> Result<Json<ListResponse<Transaction>>, HttpError> {
    let page = query.page()?;
    let ledger = &state.services.ledger;
    let result = ledger.list(user, account, query.filter()?, page).await?;
    Ok(Json(ListResponse {
        items: contracts(&state, user, result.items).await?,
        total: result.total,
    }))
}

#[utoipa::path(
    post,
    path = "/accounts/{accountId}/transactions",
    tag = "transactions",
    security(("bearerAuth" = [])),
    params(("accountId" = Uuid, Path)),
    request_body= TransactionInput,
    responses(
        (status = CREATED, description = "Created; `null` when a rule deleted it", body = DetailsResponse<Option<Transaction>>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn create_transaction(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams(account): PathParams<Uuid>,
    JsonBody(body): JsonBody<TransactionInput>,
) -> Result<(StatusCode, Json<DetailsResponse<Option<Transaction>>>), HttpError> {
    let ledger = &state.services.ledger;
    let created = ledger.create(user, account, core_input(body)).await?;
    let items = contracts(&state, user, created.into_iter().collect()).await?;
    Ok((StatusCode::CREATED, details(items.into_iter().next())))
}

#[utoipa::path(
    post,
    path = "/accounts/{accountId}/transactions/batch",
    tag = "transactions",
    security(("bearerAuth" = [])),
    params(("accountId" = Uuid, Path)),
    request_body= BatchTransactionsRequest,
    responses(
        (status = CREATED, description = "Added to the import; those a rule deleted are left out", body = ListResponse<Transaction>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn create_batch(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams(account): PathParams<Uuid>,
    JsonBody(body): JsonBody<BatchTransactionsRequest>,
) -> Result<(StatusCode, Json<ListResponse<Transaction>>), HttpError> {
    let inputs = body.items.into_iter().map(core_input).collect();
    let ledger = &state.services.ledger;
    let created = ledger
        .create_batch(user, account, body.import_id, inputs)
        .await?;
    let items = contracts(&state, user, created).await?;
    Ok((StatusCode::CREATED, crate::list(items)))
}

#[utoipa::path(
    put,
    path = "/accounts/{accountId}/transactions/batch",
    tag = "transactions",
    security(("bearerAuth" = [])),
    params(("accountId" = Uuid, Path)),
    request_body= UpdateTransactionsRequest,
    responses(
        (status = OK, description = "All of them replaced, or none", body = DetailsResponse<UpdatedTransactions>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn update_batch(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams(account): PathParams<Uuid>,
    JsonBody(body): JsonBody<UpdateTransactionsRequest>,
) -> Result<Json<DetailsResponse<UpdatedTransactions>>, HttpError> {
    let items = body.items.into_iter();
    let items = items.map(|item| (item.id, core_input(item.values), item.updated_at));
    let ledger = &state.services.ledger;
    let updated = ledger.update_many(user, account, items.collect()).await?;
    Ok(details(UpdatedTransactions {
        updated: updated as u64,
    }))
}

#[utoipa::path(
    post,
    path = "/accounts/{accountId}/transactions/batch/delete",
    tag = "transactions",
    security(("bearerAuth" = [])),
    params(("accountId" = Uuid, Path)),
    request_body= DeleteTransactionsRequest,
    responses(
        (status = OK, description = "All of them deleted, or none", body = DetailsResponse<DeletedTransactions>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn delete_batch(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams(account): PathParams<Uuid>,
    JsonBody(body): JsonBody<DeleteTransactionsRequest>,
) -> Result<Json<DetailsResponse<DeletedTransactions>>, HttpError> {
    let ledger = &state.services.ledger;
    let versions = body.versions.unwrap_or_default();
    let items = body
        .ids
        .into_iter()
        .map(|id| (id, versions.get(&id).copied()));
    let deleted = ledger.delete_many(user, account, items.collect()).await?;
    Ok(details(DeletedTransactions {
        deleted: deleted as u64,
    }))
}

#[utoipa::path(
    get,
    path = "/accounts/{accountId}/transactions/summary",
    tag = "transactions",
    security(("bearerAuth" = [])),
    params(("accountId" = Uuid, Path), TransactionsQuery),
    responses(
        (status = OK, description = "Balances and totals of the range", body = DetailsResponse<RangeSummary>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn range_summary(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams(account): PathParams<Uuid>,
    QueryParams(query): QueryParams<TransactionsQuery>,
) -> Result<Json<DetailsResponse<RangeSummary>>, HttpError> {
    let ledger = &state.services.ledger;
    let today = state.today(query.today);
    let summary = ledger
        .summary(user, account, query.filter()?, today)
        .await?;
    Ok(details(RangeSummary {
        from: summary.range.from,
        to: summary.range.to,
        opening: summary.opening,
        closing: summary.closing,
        amount_credit: summary.credit,
        amount_debit: summary.debit,
        transaction_count: summary.count,
    }))
}

#[utoipa::path(
    get,
    path = "/accounts/{accountId}/transactions/balance",
    tag = "transactions",
    security(("bearerAuth" = [])),
    params(("accountId" = Uuid, Path), BalanceQuery),
    responses(
        (status = OK, description = "The balance at the end of the day", body = DetailsResponse<Balance>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn balance_on(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams(account): PathParams<Uuid>,
    QueryParams(BalanceQuery { on }): QueryParams<BalanceQuery>,
) -> Result<Json<DetailsResponse<Balance>>, HttpError> {
    let balance = state.services.ledger.balance(user, account, on).await?;
    Ok(details(Balance { on, balance }))
}

#[utoipa::path(
    put,
    path = "/accounts/{accountId}/transactions/{transactionId}",
    tag = "transactions",
    security(("bearerAuth" = [])),
    params(("accountId" = Uuid, Path), ("transactionId" = Uuid, Path)),
    request_body= TransactionInput,
    responses(
        (status = OK, description = "Replaced", body = DetailsResponse<Transaction>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn update_transaction(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams((account, id)): PathParams<(Uuid, Uuid)>,
    JsonBody(body): JsonBody<TransactionInput>,
) -> Result<Json<DetailsResponse<Transaction>>, HttpError> {
    let ledger = &state.services.ledger;
    let updated = ledger.update(user, account, id, core_input(body)).await?;
    let (accounts, taxonomy) = directories(&state, user).await?;
    Ok(details(contract(&accounts, &taxonomy, updated)?))
}

#[utoipa::path(
    delete,
    path = "/accounts/{accountId}/transactions/{transactionId}",
    tag = "transactions",
    security(("bearerAuth" = [])),
    params(("accountId" = Uuid, Path), ("transactionId" = Uuid, Path)),
    responses(
        (status = NO_CONTENT, description = "Deleted"),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn delete_transaction(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams((account, id)): PathParams<(Uuid, Uuid)>,
) -> Result<StatusCode, HttpError> {
    let ledger = &state.services.ledger;
    ledger.delete_many(user, account, vec![(id, None)]).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/accounts/{accountId}/transaction-imports",
    tag = "transactions",
    security(("bearerAuth" = [])),
    params(("accountId" = Uuid, Path)),
    responses(
        (status = CREATED, description = "An empty import to add batches to", body = DetailsResponse<TransactionImport>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn create_import(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams(account): PathParams<Uuid>,
) -> Result<(StatusCode, Json<DetailsResponse<TransactionImport>>), HttpError> {
    let import = state.services.ledger.create_import(user, account).await?;
    let body = TransactionImport {
        id: import.id,
        account_id: import.account_id,
        created_at: import.created_at,
    };
    Ok((StatusCode::CREATED, details(body)))
}

#[utoipa::path(
    delete,
    path = "/accounts/{accountId}/transaction-imports/{importId}",
    tag = "transactions",
    security(("bearerAuth" = [])),
    params(("accountId" = Uuid, Path), ("importId" = Uuid, Path)),
    responses(
        (status = NO_CONTENT, description = "Deleted with its transactions"),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn delete_import(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams((account, id)): PathParams<(Uuid, Uuid)>,
) -> Result<StatusCode, HttpError> {
    state
        .services
        .ledger
        .delete_import(user, account, id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) fn core_input(input: TransactionInput) -> entities::TransactionInput {
    entities::TransactionInput {
        date: input.date,
        amount: input.amount,
        source_account_id: input.source_account_id,
        destination_account_id: input.destination_account_id,
        description: input.description,
        ref_no: input.ref_no,
        category_id: input.category_id,
        subcategory_id: input.subcategory_id,
        tag_ids: input.tag_ids,
    }
}

async fn directories(
    state: &Books,
    user: UserId,
) -> DomainResult<(AccountDirectory, TaxonomyDirectory)> {
    let services = &state.services;
    tokio::try_join!(
        services.accounts.directory(user),
        services.taxonomy.directory(user)
    )
}

async fn contracts(
    state: &Books,
    user: UserId,
    items: Vec<entities::Transaction>,
) -> DomainResult<Vec<Transaction>> {
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let (accounts, taxonomy) = directories(state, user).await?;
    items
        .into_iter()
        .map(|item| contract(&accounts, &taxonomy, item))
        .collect()
}

fn contract(
    accounts: &AccountDirectory,
    taxonomy: &TaxonomyDirectory,
    item: entities::Transaction,
) -> DomainResult<Transaction> {
    let party = |id| {
        accounts.require(id).map(|account| TransactionParty {
            id,
            label: account.label.clone(),
            account_type: contract_type(account.account_type),
        })
    };
    let category = |id| {
        taxonomy.category(id).map(|category| TaxonomyRef {
            id,
            name: category.name.clone(),
        })
    };
    let values = item.values;
    Ok(Transaction {
        id: item.id,
        date: values.date,
        amount: values.amount,
        source: party(values.source_account_id)?,
        destination: party(values.destination_account_id)?,
        description: values.description,
        ref_no: values.ref_no,
        import_id: item.import_id,
        category: values.category_id.and_then(category),
        subcategory: values.subcategory_id.and_then(category),
        tags: values
            .tag_ids
            .into_iter()
            .filter_map(|id| taxonomy.tag(id))
            .map(|tag| TaxonomyRef {
                id: tag.id,
                name: tag.name.clone(),
            })
            .collect(),
        created_at: item.created_at,
        updated_at: item.updated_at,
    })
}
