use super::services::Product;
use sqlx::PgPool;
use std::sync::RwLock;

pub const MAX_MODULE: u32 = 1_000_000;

// A virtual catalogue makes the cost of a lookup independent of the catalogue size.
pub fn product(id: u32) -> Product {
    if id == 0 {
        Product {
            slug: "example-product".into(),
            name: "Signal module".into(),
            meta_title: None,
            number: id,
        }
    } else {
        Product {
            slug: format!("module-{id}"),
            name: format!("Module {id}"),
            meta_title: (id == 42).then(|| "Module 42 specifications · Strata".into()),
            number: id,
        }
    }
}

pub async fn label(pool: Option<&PgPool>, local: &RwLock<String>) -> Result<String, sqlx::Error> {
    let Some(pool) = pool else {
        return Ok(local.read().unwrap().clone());
    };
    // A public PostgreSQL setting as a schema-free example of a parameterized query.
    sqlx::query_scalar("SELECT left(COALESCE(NULLIF(current_setting($1, true), ''), $2), 60)")
        .bind("strata.label")
        .bind("Reference series")
        .fetch_one(pool)
        .await
}
