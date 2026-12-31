use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use std::time::Duration;

pub async fn connect(url: Option<&str>) -> Result<Option<PgPool>, sqlx::Error> {
    let Some(url) = url else { return Ok(None) };
    let options = url
        .parse::<PgConnectOptions>()?
        .statement_cache_capacity(64)
        .options([("statement_timeout", "4s")]);
    PgPoolOptions::new()
        .max_connections(8)
        .acquire_timeout(Duration::from_secs(3))
        .connect_with(options)
        .await
        .map(Some)
}
