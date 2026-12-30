use rust_axum_react::{app::services::Catalog, framework::database::connect};
use std::sync::Arc;

#[tokio::test]
async fn optional_and_invalid_databases_are_distinct() {
    assert!(connect(None).await.unwrap().is_none());
    assert!(connect(Some("invalid")).await.is_err());
    let catalog = Catalog::new(None);
    let first = catalog.settings().await.unwrap();
    let second = catalog.settings().await.unwrap();
    assert!(Arc::ptr_eq(&first, &second));
    catalog.clear();
    assert!(!Arc::ptr_eq(&first, &catalog.settings().await.unwrap()));
}

#[test]
fn configured_database_failure_stops_startup_without_leaking_credentials() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_rust-axum-react"))
        .env(
            "DATABASE_URL",
            "postgres://demo:secret-placeholder@127.0.0.1:1/demo",
        )
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("PostgreSQL connection failed"));
    assert!(!String::from_utf8_lossy(&output.stderr).contains("secret-placeholder"));
    assert!(!String::from_utf8_lossy(&output.stdout).contains("secret-placeholder"));
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL or node scripts/test-postgres.mjs"]
async fn postgres_pool_concurrent_queries_and_transactions() {
    let url = std::env::var("TEST_DATABASE_URL").expect("set TEST_DATABASE_URL");
    let pool = connect(Some(&url)).await.unwrap().unwrap();
    let query = |number: i32| {
        sqlx::query_scalar::<_, i32>("SELECT $1::integer + 1")
            .bind(number)
            .fetch_one(&pool)
    };
    assert_eq!(tokio::try_join!(query(1), query(2)).unwrap(), (2, 3));
    let mut tx = pool.begin().await.unwrap();
    let value: String = sqlx::query_scalar("SELECT current_setting($1)")
        .bind("statement_timeout")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(value, "4s");
    tx.commit().await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT 1").execute(&mut *tx).await.unwrap();
    tx.rollback().await.unwrap();
    let catalog = Catalog::new(Some(pool.clone()));
    let first = catalog.settings().await.unwrap();
    assert!(!first.label.is_empty());
    assert!(Arc::ptr_eq(&first, &catalog.settings().await.unwrap()));
    pool.close().await;
    catalog.invalidate_settings();
    assert!(catalog.settings().await.is_err());
}
