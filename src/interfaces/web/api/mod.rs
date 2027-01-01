//! The JSON API under `/api`, with its `OpenAPI` document.

pub mod captures;
mod intake;
mod items;
mod search;
mod settings;

use axum::extract::DefaultBodyLimit;
use utoipa::OpenApi;
use utoipa_axum::router::{OpenApiRouter, UtoipaMethodRouterExt};
use utoipa_axum::routes;

use super::AppState;

#[derive(OpenApi)]
#[openapi(
    info(
        title = "folio",
        description = "The catalogue API: the intake queue, captures, search, and settings"
    ),
    tags(
        (name = "intake", description = "The queue of files and captures to identify and apply"),
        (name = "captures", description = "The phone capture app's endpoints"),
        (name = "catalogue", description = "Search and reading progress"),
        (name = "settings", description = "The configured fields, subjects, and forms"),
    )
)]
struct ApiDoc;

/// Every API route with its documentation.
pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::with_openapi(ApiDoc::openapi())
        .routes(routes!(intake::list))
        .routes(routes!(intake::get))
        .routes(routes!(intake::scan))
        .routes(routes!(intake::physical))
        .routes(routes!(intake::identify))
        .routes(routes!(intake::edit))
        .routes(routes!(intake::apply))
        .routes(routes!(intake::reject))
        .routes(routes!(captures::create).layer(DefaultBodyLimit::max(captures::BODY_LIMIT)))
        .routes(routes!(captures::owned))
        .routes(routes!(search::search))
        .routes(routes!(items::progress))
        .routes(routes!(settings::fields))
        .routes(routes!(settings::genres))
        .routes(routes!(settings::forms))
}

/// The `OpenAPI` document of the API.
#[must_use]
pub fn openapi() -> utoipa::openapi::OpenApi {
    router().into_openapi()
}
