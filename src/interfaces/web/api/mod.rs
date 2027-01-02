//! The JSON API under `/api`, with its `OpenAPI` document.

mod agents;
mod appearance;
mod bulk;
pub mod captures;
mod editions;
mod intake;
mod items;
mod library;
mod loans;
mod locations;
mod page;
mod pages;
mod rules;
mod search;
mod settings;
mod works;

use axum::extract::DefaultBodyLimit;
use utoipa::OpenApi;
use utoipa_axum::router::{OpenApiRouter, UtoipaMethodRouterExt};
use utoipa_axum::routes;

use super::AppState;
use crate::core::model::library::{Axis, Holding, Order, Sort};
use crate::core::model::work::ReadingStatus;

#[derive(OpenApi)]
#[openapi(
    info(
        title = "folio",
        description = "The catalogue API: the catalogue, the intake queue, captures, search, and settings"
    ),
    tags(
        (name = "intake", description = "The queue of files and captures to identify and apply"),
        (name = "captures", description = "The phone capture app's endpoints"),
        (name = "catalogue", description = "The works, editions, items, agents, locations, and loans, with search, reading progress, the library's shelf view and work pages, and bulk edit"),
        (name = "settings", description = "The configured fields, subjects, and forms, and the appearance"),
    ),
    components(schemas(Axis, Holding, Order, ReadingStatus, Sort))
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
        .routes(routes!(intake::trash))
        .routes(routes!(intake::photo))
        .routes(routes!(captures::create).layer(DefaultBodyLimit::max(captures::BODY_LIMIT)))
        .routes(routes!(captures::owned))
        .routes(routes!(captures::copy_fields))
        .routes(routes!(captures::isbn))
        .routes(routes!(captures::cover))
        .routes(routes!(search::search))
        .routes(routes!(works::list, works::create))
        .routes(routes!(works::get, works::update, works::delete))
        .routes(routes!(works::set_subjects))
        .routes(routes!(works::page))
        .routes(routes!(works::revision, works::save_revision))
        .routes(routes!(library::works))
        .routes(routes!(library::tree))
        .routes(routes!(bulk::preview))
        .routes(routes!(bulk::apply))
        .routes(routes!(bulk::undo))
        .routes(routes!(bulk::last))
        .routes(routes!(editions::list, editions::create))
        .routes(routes!(editions::get, editions::update, editions::delete))
        .routes(routes!(editions::add_part))
        .routes(routes!(editions::remove_part))
        .routes(routes!(editions::cover))
        .routes(routes!(items::list, items::create))
        .routes(routes!(items::get, items::update, items::delete))
        .routes(routes!(items::progress))
        .routes(routes!(items::open))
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
        .routes(routes!(appearance::get, appearance::set))
        .routes(routes!(appearance::css))
}

/// The `OpenAPI` document of the API.
#[must_use]
pub fn openapi() -> utoipa::openapi::OpenApi {
    router().into_openapi()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    const METHODS: [&str; 9] = [
        "get", "put", "post", "delete", "options", "head", "patch", "trace", "query",
    ];

    #[test]
    fn every_operation_has_an_id_that_no_other_operation_shares() {
        let document = serde_json::to_value(openapi()).unwrap();
        let mut operations: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for (path, item) in document["paths"].as_object().unwrap() {
            for method in METHODS {
                if let Some(operation) = item.get(method) {
                    let id = operation["operationId"].as_str().unwrap_or_default();
                    operations
                        .entry(id)
                        .or_default()
                        .push(format!("{method} {path}"));
                }
            }
        }
        let shared: Vec<_> = operations
            .iter()
            .filter(|(id, named)| id.is_empty() || named.len() > 1)
            .collect();
        assert!(shared.is_empty(), "{shared:?}");
    }
}
