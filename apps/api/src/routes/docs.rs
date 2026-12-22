//! OpenAPI document (`/doc`) and Swagger UI (`/ui`): compiled with the `docs` feature and mounted
//! only in `local`. See `docs/openapi.md`.

use axum::Router;
use axum::http::HeaderValue;
use axum::http::header::CONTENT_SECURITY_POLICY;
use axum::middleware::map_response;
use axum::response::Response;
use networthdb_database::DbPool;
use utoipa::openapi::OpenApi as OpenApiDocument;
use utoipa_swagger_ui::{Config, SwaggerUi};

/// Swagger UI runs its own scripts and styles and calls the API; nothing comes from another host.
/// It sets one inline style, which a browser blocks without `'unsafe-inline'`.
const SWAGGER_UI_POLICY: &str = "default-src 'none'; script-src 'self'; \
    style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; \
    base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// Swagger UI is compiled into the binary, so the page makes no third-party request.
/// `validator_url("none")` keeps it from sending the spec address to validator.swagger.io.
pub fn router(openapi: OpenApiDocument) -> Router<DbPool> {
    let swagger = SwaggerUi::new("/ui")
        .url("/doc", openapi)
        .config(Config::from("/doc").validator_url("none"));
    Router::from(swagger).layer(map_response(swagger_policy))
}

async fn swagger_policy(mut response: Response) -> Response {
    response.headers_mut().insert(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(SWAGGER_UI_POLICY),
    );
    response
}

#[cfg(test)]
mod tests {
    use axum::http::StatusCode;
    use axum::http::header::CONTENT_SECURITY_POLICY;
    use networthdb_core::Environment;

    use crate::helpers::testing::{app, app_with, config, get};
    use crate::routes::docs::SWAGGER_UI_POLICY;

    #[tokio::test]
    async fn serves_the_openapi_document() {
        let response = get(app().await, "/doc").await;
        assert_eq!(response.status, StatusCode::OK);
        assert_eq!(response.body["info"]["title"], "NetworthDB API");
        assert_eq!(
            response.body["info"]["license"]["name"],
            "PolyForm-Noncommercial-1.0.0"
        );
        assert!(response.body["paths"]["/health/ready"].is_object());
        assert!(response.body["paths"]["/api/v1/accounts/{accountId}/transactions"].is_object());
        assert!(response.body["paths"]["/api/auth/opaque/login/start"].is_object());
        assert!(response.body["components"]["schemas"]["ErrorResponse"].is_object());
    }

    #[tokio::test]
    async fn serves_swagger_ui_from_the_binary() {
        for path in ["/ui/", "/ui/swagger-ui-bundle.js", "/ui/swagger-ui.css"] {
            let response = get(app().await, path).await;
            assert_eq!(response.status, StatusCode::OK, "{path}");
            assert_eq!(response.headers[CONTENT_SECURITY_POLICY], SWAGGER_UI_POLICY);
        }
    }

    #[tokio::test]
    async fn stays_closed_outside_local() {
        for environment in [
            Environment::Development,
            Environment::Staging,
            Environment::Production,
        ] {
            let settings = crate::AppConfig {
                environment,
                ..config()
            };
            for path in ["/doc", "/ui", "/ui/"] {
                let response = get(app_with(settings.clone()).await, path).await;
                assert_eq!(response.status, StatusCode::NOT_FOUND, "{path}");
            }
        }
    }
}
