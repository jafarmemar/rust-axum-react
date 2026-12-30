use super::repository;
use crate::framework::cache::{Cache, Key};
use axum::{body::Bytes, http::StatusCode};
use serde::Serialize;
use sqlx::PgPool;
use std::sync::{Arc, RwLock};

#[derive(Serialize)]
pub struct Product {
    pub slug: String,
    pub name: String,
    #[serde(skip)]
    pub meta_title: Option<String>,
    pub number: u32,
}

#[derive(Serialize)]
pub struct Settings {
    pub label: String,
}

pub struct Catalog {
    pub(crate) pool: Option<PgPool>,
    label: RwLock<String>,
    data: Cache<Arc<Settings>>,
    pub responses: Cache<Bytes>,
}

impl Catalog {
    pub fn new(pool: Option<PgPool>) -> Self {
        Self {
            pool,
            label: RwLock::new("Reference series".into()),
            data: Cache::new(8),
            responses: Cache::new(128),
        }
    }

    pub fn product(slug: &str) -> Option<Product> {
        if slug == "example-product" {
            return Some(repository::product(0));
        }
        let digits = slug.strip_prefix("module-")?;
        if digits.starts_with('0') || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let id = digits.parse::<u32>().ok()?;
        (id <= repository::MAX_MODULE).then(|| repository::product(id))
    }

    pub fn products(offset: u32, limit: u32) -> Result<Vec<Product>, StatusCode> {
        if !(1..=50).contains(&limit) {
            return Err(StatusCode::BAD_REQUEST);
        }
        Ok((offset..=repository::MAX_MODULE)
            .take(limit as usize)
            .map(repository::product)
            .collect())
    }

    pub async fn settings(&self) -> Result<Arc<Settings>, StatusCode> {
        let result = self
            .data
            .get_or_try_init(Key::new("data", "settings", "public"), || async {
                repository::label(self.pool.as_ref(), &self.label)
                    .await
                    .map(|label| Arc::new(Settings { label }))
                    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)
            })
            .await?;
        Ok(result.value)
    }

    pub(crate) fn update_demo(&self, label: &str) -> Result<(), StatusCode> {
        let label = label.trim();
        if label.is_empty() || label.chars().count() > 60 || label.chars().any(char::is_control) {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
        *self.label.write().unwrap() = label.to_owned();
        self.invalidate_settings();
        Ok(())
    }

    pub fn invalidate_settings(&self) {
        // Drop the source first, then all derived HTML and JSON variants.
        self.data.invalidate_group("settings");
        self.responses.invalidate_group("settings");
    }

    pub fn clear(&self) {
        self.data.clear();
        self.responses.clear();
    }
}
