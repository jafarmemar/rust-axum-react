use super::{
    State,
    services::{Catalog, Product},
};
use crate::framework::{cache::Key, http::same_origin};
use axum::{
    Json, Router,
    extract::{Path, Query, State as Shared},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Deserialize;

pub fn routes() -> Router<State> {
    Router::new()
        .route("/products", get(products))
        .route("/products/{slug}", get(product))
        .route("/settings", get(settings).put(update))
        .fallback(|| async { StatusCode::NOT_FOUND })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    offset: Option<u32>,
    limit: Option<u32>,
}

async fn products(Query(page): Query<Page>) -> Result<Json<Vec<Product>>, StatusCode> {
    Catalog::products(page.offset.unwrap_or(0), page.limit.unwrap_or(6)).map(Json)
}

async fn product(Path(slug): Path<String>) -> Result<Json<Product>, StatusCode> {
    Catalog::product(&slug)
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

async fn settings(Shared(app): Shared<State>) -> Result<Response, StatusCode> {
    let key = Key::new("json", "settings", "public");
    let catalog = app.catalog()?;
    let loaded = catalog
        .responses
        .get_or_try_init(key, || async {
            let settings = catalog.settings().await?;
            serde_json::to_vec(&*settings)
                .map(Into::into)
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
        })
        .await?;
    Ok((
        [
            (header::CONTENT_TYPE.as_str(), "application/json"),
            ("x-cache", loaded.status),
        ],
        loaded.value,
    )
        .into_response())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Update {
    label: String,
}

async fn update(
    Shared(app): Shared<State>,
    headers: HeaderMap,
    Json(input): Json<Update>,
) -> Result<StatusCode, StatusCode> {
    if !app.demo_writes {
        return Err(StatusCode::NOT_FOUND);
    }
    if !same_origin(&headers) || headers[header::ORIGIN] != app.local_origin {
        return Err(StatusCode::FORBIDDEN);
    }
    app.catalog()?.update_demo(&input.label)?;
    Ok(StatusCode::NO_CONTENT)
}
