//! The JSON API under `/api`, with its `OpenAPI` document.

mod agents;
pub mod captures;
mod editions;
mod intake;
mod items;
mod loans;
mod locations;
mod page;
mod rules;
mod search;
mod settings;
mod works;

use axum::extract::DefaultBodyLimit;
use utoipa::OpenApi;
use utoipa_axum::router::{OpenApiRouter, UtoipaMethodRouterExt};
use utoipa_axum::routes;

use super::AppState;

#[derive(OpenApi)]
#[openapi(
    info(
        title = "folio",
        description = "The catalogue API: the catalogue, the intake queue, captures, search, and settings"
    ),
    tags(
        (name = "intake", description = "The queue of files and captures to identify and apply"),
        (name = "captures", description = "The phone capture app's endpoints"),
        (name = "catalogue", description = "The works, editions, items, agents, locations, and loans, with search and reading progress"),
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
        .routes(routes!(intake::photo))
        .routes(routes!(captures::create).layer(DefaultBodyLimit::max(captures::BODY_LIMIT)))
        .routes(routes!(captures::owned))
        .routes(routes!(captures::copy_fields))
        .routes(routes!(search::search))
        .routes(routes!(works::list, works::create))
        .routes(routes!(works::get, works::update, works::delete))
        .routes(routes!(works::set_subjects))
        .routes(routes!(editions::list, editions::create))
        .routes(routes!(editions::get, editions::update, editions::delete))
        .routes(routes!(editions::add_part))
        .routes(routes!(editions::remove_part))
        .routes(routes!(items::list, items::create))
        .routes(routes!(items::get, items::update, items::delete))
        .routes(routes!(items::progress))
        .routes(routes!(loans::lend))
        .routes(routes!(loans::close))
        .routes(routes!(agents::list, agents::create))
        .routes(routes!(agents::get, agents::update, agents::delete))
        .routes(routes!(agents::link, agents::unlink))
        .routes(routes!(locations::list, locations::create))
        .routes(routes!(
            locations::get,
            locations::update,
            locations::delete
        ))
        .routes(routes!(settings::fields))
        .routes(routes!(settings::genres))
        .routes(routes!(settings::forms))
}

/// The `OpenAPI` document of the API.
#[must_use]
pub fn openapi() -> utoipa::openapi::OpenApi {
    router().into_openapi()
}
