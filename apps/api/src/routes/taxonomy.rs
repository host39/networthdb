use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use networthdb_contracts::{
    Category, CreateCategoryRequest, CreateTagRequest, DetailsResponse, ErrorResponse,
    ListResponse, RenameRequest, Tag,
};
use networthdb_core::domains::taxonomy::entities;
use networthdb_middleware::{Caller, HttpError, JsonBody, PathParams, QueryParams};
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::config::AppState;
use crate::routes::{details, list};

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_categories, create_category))
        .routes(routes!(rename_category, delete_category))
        .routes(routes!(list_tags, create_tag))
        .routes(routes!(rename_tag, delete_tag))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(rename_all = "camelCase")]
struct CategoriesQuery {
    /// Part of the name.
    q: Option<String>,
    parent_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct TagsQuery {
    /// Part of the name.
    q: Option<String>,
}

#[utoipa::path(
    get,
    path = "/categories",
    tag = "taxonomy",
    security(("bearerAuth" = [])),
    params(CategoriesQuery),
    responses(
        (status = OK, description = "Categories and subcategories by name", body = ListResponse<Category>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn list_categories(
    State(state): State<AppState>,
    Caller(user): Caller,
    QueryParams(query): QueryParams<CategoriesQuery>,
) -> Result<Json<ListResponse<Category>>, HttpError> {
    let taxonomy = &state.services.taxonomy;
    let categories = taxonomy
        .categories(user, query.parent_id, query.q.as_deref())
        .await?;
    Ok(list(categories.into_iter().map(category).collect()))
}

#[utoipa::path(
    post,
    path = "/categories",
    tag = "taxonomy",
    security(("bearerAuth" = [])),
    request_body= CreateCategoryRequest,
    responses(
        (status = CREATED, description = "Created", body = DetailsResponse<Category>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn create_category(
    State(state): State<AppState>,
    Caller(user): Caller,
    JsonBody(body): JsonBody<CreateCategoryRequest>,
) -> Result<(StatusCode, Json<DetailsResponse<Category>>), HttpError> {
    let taxonomy = &state.services.taxonomy;
    let created = taxonomy
        .create_category(user, body.parent_id, &body.name)
        .await?;
    Ok((StatusCode::CREATED, details(category(created))))
}

#[utoipa::path(
    patch,
    path = "/categories/{categoryId}",
    tag = "taxonomy",
    security(("bearerAuth" = [])),
    params(("categoryId" = Uuid, Path)),
    request_body= RenameRequest,
    responses(
        (status = OK, description = "Renamed", body = DetailsResponse<Category>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn rename_category(
    State(state): State<AppState>,
    Caller(user): Caller,
    PathParams(id): PathParams<Uuid>,
    JsonBody(body): JsonBody<RenameRequest>,
) -> Result<Json<DetailsResponse<Category>>, HttpError> {
    let taxonomy = &state.services.taxonomy;
    let renamed = taxonomy.rename_category(user, id, &body.name).await?;
    Ok(details(category(renamed)))
}

#[utoipa::path(
    delete,
    path = "/categories/{categoryId}",
    tag = "taxonomy",
    security(("bearerAuth" = [])),
    params(("categoryId" = Uuid, Path)),
    responses(
        (status = NO_CONTENT, description = "Deleted with its subcategories; transactions lose them"),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn delete_category(
    State(state): State<AppState>,
    Caller(user): Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<StatusCode, HttpError> {
    state.services.taxonomy.delete_category(user, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get,
    path = "/tags",
    tag = "taxonomy",
    security(("bearerAuth" = [])),
    params(TagsQuery),
    responses(
        (status = OK, description = "Tags by name", body = ListResponse<Tag>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn list_tags(
    State(state): State<AppState>,
    Caller(user): Caller,
    QueryParams(query): QueryParams<TagsQuery>,
) -> Result<Json<ListResponse<Tag>>, HttpError> {
    let tags = state
        .services
        .taxonomy
        .tags(user, query.q.as_deref())
        .await?;
    Ok(list(tags.into_iter().map(tag).collect()))
}

#[utoipa::path(
    post,
    path = "/tags",
    tag = "taxonomy",
    security(("bearerAuth" = [])),
    request_body= CreateTagRequest,
    responses(
        (status = CREATED, description = "Created", body = DetailsResponse<Tag>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn create_tag(
    State(state): State<AppState>,
    Caller(user): Caller,
    JsonBody(body): JsonBody<CreateTagRequest>,
) -> Result<(StatusCode, Json<DetailsResponse<Tag>>), HttpError> {
    let created = state.services.taxonomy.create_tag(user, &body.name).await?;
    Ok((StatusCode::CREATED, details(tag(created))))
}

#[utoipa::path(
    patch,
    path = "/tags/{tagId}",
    tag = "taxonomy",
    security(("bearerAuth" = [])),
    params(("tagId" = Uuid, Path)),
    request_body= RenameRequest,
    responses(
        (status = OK, description = "Renamed", body = DetailsResponse<Tag>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn rename_tag(
    State(state): State<AppState>,
    Caller(user): Caller,
    PathParams(id): PathParams<Uuid>,
    JsonBody(body): JsonBody<RenameRequest>,
) -> Result<Json<DetailsResponse<Tag>>, HttpError> {
    let taxonomy = &state.services.taxonomy;
    let renamed = taxonomy.rename_tag(user, id, &body.name).await?;
    Ok(details(tag(renamed)))
}

#[utoipa::path(
    delete,
    path = "/tags/{tagId}",
    tag = "taxonomy",
    security(("bearerAuth" = [])),
    params(("tagId" = Uuid, Path)),
    responses(
        (status = NO_CONTENT, description = "Deleted; transactions lose it"),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn delete_tag(
    State(state): State<AppState>,
    Caller(user): Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<StatusCode, HttpError> {
    state.services.taxonomy.delete_tag(user, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

fn category(category: entities::Category) -> Category {
    Category {
        id: category.id,
        parent_id: category.parent_id,
        name: category.name,
        created_at: category.created_at,
        updated_at: category.updated_at,
    }
}

fn tag(tag: entities::Tag) -> Tag {
    Tag {
        id: tag.id,
        name: tag.name,
        created_at: tag.created_at,
        updated_at: tag.updated_at,
    }
}
