use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use networthdb_contracts::{
    ApplyReport, ApplyRulesRequest, CreateRuleGroupRequest, CreateRuleRequest, DetailsResponse,
    ErrorResponse, ListResponse, Rule, RuleGroup, RuleTest, TestRuleRequest, TransactionInput,
    UpdateRuleGroupRequest, UpdateRuleRequest,
};
use networthdb_core::domains::ledger::repositories::TransactionFilter;
use networthdb_core::domains::rules::entities::{
    self, Action, Condition, RuleGroupInput, RuleInput, parse_actions,
};
use networthdb_core::domains::rules::services::{self, RuleScope};
use networthdb_core::shared::dates::DateRange;
use networthdb_core::{DomainError, UserId};
use networthdb_middleware::{Caller, HttpError, JsonBody, PathParams, QueryParams};
use serde::Deserialize;
use serde_json::Value;
use tokio::sync::Semaphore;
use utoipa::IntoParams;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::accounts::set;
use crate::limits::UserSlots;
use crate::state::Books;
use crate::transactions::core_input;
use crate::{details, list};

const RULE_DEADLINE: Duration = Duration::from_secs(20);
static RULE_USERS: UserSlots = UserSlots::new();
static RULE_RUNS: Semaphore = Semaphore::const_new(4);

pub fn router() -> OpenApiRouter<Books> {
    OpenApiRouter::new()
        .routes(routes!(list_groups, create_group))
        .routes(routes!(get_group, update_group, delete_group))
        .routes(routes!(apply_group))
        .routes(routes!(list_rules, create_rule))
        .routes(routes!(get_rule, update_rule, delete_rule))
        .routes(routes!(apply_rule))
        .routes(routes!(test_rule))
        .routes(routes!(test_rule_draft))
}

#[utoipa::path(
    get,
    path = "/rule-groups",
    tag = "rules",
    security(("bearerAuth" = [])),
    responses(
        (status = OK, description = "Rule groups in the order they run", body = ListResponse<RuleGroup>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn list_groups(
    State(state): State<Books>,
    Caller(user): Caller,
) -> Result<Json<ListResponse<RuleGroup>>, HttpError> {
    let groups = state.services.rules.groups(user).await?;
    Ok(list(groups.into_iter().map(group).collect()))
}

#[utoipa::path(
    post,
    path = "/rule-groups",
    tag = "rules",
    security(("bearerAuth" = [])),
    request_body= CreateRuleGroupRequest,
    responses(
        (status = CREATED, description = "Created", body = DetailsResponse<RuleGroup>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn create_group(
    State(state): State<Books>,
    Caller(user): Caller,
    JsonBody(body): JsonBody<CreateRuleGroupRequest>,
) -> Result<(StatusCode, Json<DetailsResponse<RuleGroup>>), HttpError> {
    let input = RuleGroupInput {
        title: body.title,
        description: body.description,
        sort_order: body.sort_order.unwrap_or(0),
        active: body.active.unwrap_or(true),
    };
    let created = state.services.rules.create_group(user, input).await?;
    Ok((StatusCode::CREATED, details(group(created))))
}

#[utoipa::path(
    get,
    path = "/rule-groups/{ruleGroupId}",
    tag = "rules",
    security(("bearerAuth" = [])),
    params(("ruleGroupId" = Uuid, Path)),
    responses(
        (status = OK, description = "The rule group", body = DetailsResponse<RuleGroup>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn get_group(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<Json<DetailsResponse<RuleGroup>>, HttpError> {
    let found = state.services.rules.group(user, id).await?;
    Ok(details(group(found)))
}

#[utoipa::path(
    patch,
    path = "/rule-groups/{ruleGroupId}",
    tag = "rules",
    security(("bearerAuth" = [])),
    params(("ruleGroupId" = Uuid, Path)),
    request_body= UpdateRuleGroupRequest,
    responses(
        (status = OK, description = "Updated", body = DetailsResponse<RuleGroup>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn update_group(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams(id): PathParams<Uuid>,
    JsonBody(body): JsonBody<UpdateRuleGroupRequest>,
) -> Result<Json<DetailsResponse<RuleGroup>>, HttpError> {
    let change = |input: &mut RuleGroupInput| {
        set(&mut input.title, body.title);
        set(&mut input.description, body.description);
        set(&mut input.sort_order, body.sort_order);
        set(&mut input.active, body.active);
    };
    let updated = state.services.rules.update_group(user, id, change).await?;
    Ok(details(group(updated)))
}

#[utoipa::path(
    delete,
    path = "/rule-groups/{ruleGroupId}",
    tag = "rules",
    security(("bearerAuth" = [])),
    params(("ruleGroupId" = Uuid, Path)),
    responses(
        (status = NO_CONTENT, description = "Deleted with its rules"),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn delete_group(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<StatusCode, HttpError> {
    state.services.rules.delete_group(user, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/rule-groups/{ruleGroupId}/apply",
    tag = "rules",
    security(("bearerAuth" = [])),
    params(("ruleGroupId" = Uuid, Path)),
    request_body= ApplyRulesRequest,
    responses(
        (status = OK, description = "What the active rules of the group changed", body = DetailsResponse<ApplyReport>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn apply_group(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams(id): PathParams<Uuid>,
    JsonBody(body): JsonBody<ApplyRulesRequest>,
) -> Result<Json<DetailsResponse<ApplyReport>>, HttpError> {
    apply(&state, user, RuleScope::Group(id), body).await
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(rename_all = "camelCase")]
struct RulesQuery {
    group_id: Uuid,
}

#[utoipa::path(
    get,
    path = "/rules",
    tag = "rules",
    security(("bearerAuth" = [])),
    params(RulesQuery),
    responses(
        (status = OK, description = "Rules of a group in the order they run", body = ListResponse<Rule>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn list_rules(
    State(state): State<Books>,
    Caller(user): Caller,
    QueryParams(query): QueryParams<RulesQuery>,
) -> Result<Json<ListResponse<Rule>>, HttpError> {
    let rules = state.services.rules.rules(user, query.group_id).await?;
    let items: Result<Vec<Rule>, DomainError> = rules.into_iter().map(rule).collect();
    Ok(list(items?))
}

#[utoipa::path(
    post,
    path = "/rules",
    tag = "rules",
    security(("bearerAuth" = [])),
    request_body= CreateRuleRequest,
    responses(
        (status = CREATED, description = "Created", body = DetailsResponse<Rule>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn create_rule(
    State(state): State<Books>,
    Caller(user): Caller,
    JsonBody(body): JsonBody<CreateRuleRequest>,
) -> Result<(StatusCode, Json<DetailsResponse<Rule>>), HttpError> {
    let input = RuleInput {
        title: body.title,
        description: body.description,
        sort_order: body.sort_order.unwrap_or(0),
        active: body.active.unwrap_or(true),
        stop_processing: body.stop_processing.unwrap_or(false),
        run_on_create: body.run_on_create.unwrap_or(true),
        when: Condition::parse(&body.when)?,
        actions: parse_actions(&Value::Array(body.actions))?,
    };
    let rules = &state.services.rules;
    let created = rules.create_rule(user, body.group_id, input).await?;
    Ok((StatusCode::CREATED, details(rule(created)?)))
}

#[utoipa::path(
    get,
    path = "/rules/{ruleId}",
    tag = "rules",
    security(("bearerAuth" = [])),
    params(("ruleId" = Uuid, Path)),
    responses(
        (status = OK, description = "The rule", body = DetailsResponse<Rule>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn get_rule(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<Json<DetailsResponse<Rule>>, HttpError> {
    Ok(details(rule(state.services.rules.rule(user, id).await?)?))
}

#[utoipa::path(
    patch,
    path = "/rules/{ruleId}",
    tag = "rules",
    security(("bearerAuth" = [])),
    params(("ruleId" = Uuid, Path)),
    request_body= UpdateRuleRequest,
    responses(
        (status = OK, description = "Updated", body = DetailsResponse<Rule>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn update_rule(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams(id): PathParams<Uuid>,
    JsonBody(body): JsonBody<UpdateRuleRequest>,
) -> Result<Json<DetailsResponse<Rule>>, HttpError> {
    let when = body.when.as_ref().map(Condition::parse).transpose()?;
    let actions = body
        .actions
        .map(|actions| parse_actions(&Value::Array(actions)))
        .transpose()?;
    let change = |input: &mut RuleInput| {
        set(&mut input.title, body.title);
        set(&mut input.description, body.description);
        set(&mut input.sort_order, body.sort_order);
        set(&mut input.active, body.active);
        set(&mut input.stop_processing, body.stop_processing);
        set(&mut input.run_on_create, body.run_on_create);
        set(&mut input.when, when);
        set(&mut input.actions, actions);
    };
    let updated = state.services.rules.update_rule(user, id, change).await?;
    Ok(details(rule(updated)?))
}

#[utoipa::path(
    delete,
    path = "/rules/{ruleId}",
    tag = "rules",
    security(("bearerAuth" = [])),
    params(("ruleId" = Uuid, Path)),
    responses(
        (status = NO_CONTENT, description = "Deleted"),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn delete_rule(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<StatusCode, HttpError> {
    state.services.rules.delete_rule(user, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/rules/{ruleId}/apply",
    tag = "rules",
    security(("bearerAuth" = [])),
    params(("ruleId" = Uuid, Path)),
    request_body= ApplyRulesRequest,
    responses(
        (status = OK, description = "What the rule changed, even while it is off", body = DetailsResponse<ApplyReport>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn apply_rule(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams(id): PathParams<Uuid>,
    JsonBody(body): JsonBody<ApplyRulesRequest>,
) -> Result<Json<DetailsResponse<ApplyReport>>, HttpError> {
    apply(&state, user, RuleScope::Rule(id), body).await
}

#[utoipa::path(
    post,
    path = "/rules/{ruleId}/test",
    tag = "rules",
    security(("bearerAuth" = [])),
    params(("ruleId" = Uuid, Path)),
    request_body= TransactionInput,
    responses(
        (status = OK, description = "What the rule would do to this transaction", body = DetailsResponse<RuleTest>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn test_rule(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams(id): PathParams<Uuid>,
    JsonBody(body): JsonBody<TransactionInput>,
) -> Result<Json<DetailsResponse<RuleTest>>, HttpError> {
    let rules = &state.services.rules;
    let test = rules.test(user, id, core_input(body), None).await?;
    Ok(details(test_contract(test)?))
}

#[utoipa::path(
    post,
    path = "/rules/test",
    tag = "rules",
    security(("bearerAuth" = [])),
    request_body= TestRuleRequest,
    responses(
        (status = OK, description = "What the rule would do to this transaction. Nothing is saved", body = DetailsResponse<RuleTest>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn test_rule_draft(
    State(state): State<Books>,
    Caller(user): Caller,
    JsonBody(body): JsonBody<TestRuleRequest>,
) -> Result<Json<DetailsResponse<RuleTest>>, HttpError> {
    let when = Condition::parse(&body.when)?;
    let actions = parse_actions(&Value::Array(body.actions))?;
    let rules = &state.services.rules;
    let test = rules
        .test_draft(user, when, actions, core_input(body.transaction))
        .await?;
    Ok(details(test_contract(test)?))
}

fn test_contract(test: services::RuleTest) -> Result<RuleTest, DomainError> {
    Ok(RuleTest {
        matched: test.matched,
        actions: action_values(&test.actions)?,
        warnings: test.warnings.into_iter().map(str::to_owned).collect(),
    })
}

async fn apply(
    state: &Books,
    user: UserId,
    scope: RuleScope,
    body: ApplyRulesRequest,
) -> Result<Json<DetailsResponse<ApplyReport>>, HttpError> {
    let filter = TransactionFilter {
        account_id: body.account_id,
        range: DateRange::optional(body.from, body.to)?,
        word: body.word,
        category_id: body.category_id,
        subcategory_id: body.subcategory_id,
        tag_id: body.tag_id,
        ..TransactionFilter::default()
    };
    let user_slot = RULE_USERS.take(user).ok_or_else(|| {
        DomainError::business_rule("You already have rules running.", "RULES_BUSY")
    })?;
    let worker_slot = RULE_RUNS.try_acquire().map_err(|_| {
        DomainError::business_rule("Rules are already running. Try again later.", "RULES_BUSY")
    })?;
    let turn = Arc::new((user_slot, worker_slot));
    let deadline = Instant::now() + RULE_DEADLINE;
    let rules = &state.services.rules;
    let report = rules
        .apply(user, scope, &filter, body.dry_run, async |evaluation| {
            let turn = Arc::clone(&turn);
            tokio::task::spawn_blocking(move || {
                let _turn = turn;
                evaluation.run(|| Instant::now() >= deadline)
            })
            .await
            .map_err(|error| DomainError::internal("api.rules.evaluate.failed", error))?
        })
        .await?;
    Ok(details(contract(report)))
}

fn contract(report: services::ApplyReport) -> ApplyReport {
    ApplyReport {
        matched: report.matched as u64,
        mutated: report.mutated as u64,
        deleted: report.deleted as u64,
        skipped: report.skipped as u64,
        account_ids: report.account_ids,
        earliest_date: report.earliest_date,
        warnings: report.warnings.into_iter().map(str::to_owned).collect(),
        dry_run: report.dry_run,
    }
}

fn group(group: entities::RuleGroup) -> RuleGroup {
    RuleGroup {
        id: group.id,
        sort_order: group.values.sort_order,
        active: group.values.active,
        title: group.values.title,
        description: group.values.description,
        created_at: group.created_at,
        updated_at: group.updated_at,
    }
}

fn rule(rule: entities::Rule) -> Result<Rule, DomainError> {
    let values = rule.values;
    Ok(Rule {
        id: rule.id,
        group_id: rule.group_id,
        sort_order: values.sort_order,
        active: values.active,
        stop_processing: values.stop_processing,
        run_on_create: values.run_on_create,
        title: values.title,
        description: values.description,
        when: values.when.to_json(),
        actions: action_values(&values.actions)?,
        created_at: rule.created_at,
        updated_at: rule.updated_at,
    })
}

fn action_values(actions: &[Action]) -> Result<Vec<Value>, DomainError> {
    actions
        .iter()
        .map(serde_json::to_value)
        .collect::<Result<_, _>>()
        .map_err(|error| DomainError::internal("api.rules.actions.failed", error))
}
