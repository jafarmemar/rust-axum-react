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

#[tokio::test]
#[ignore = "only run via node scripts/test-postgres.mjs in its disposable cluster"]
async fn postgres_sessions_permissions_and_cross_instance_revocation() {
    use axum::http::StatusCode;
    use rust_axum_react::{
        app::access::ROLES,
        framework::auth::{Auth, hash_password, random},
    };
    use tokio::time::{Duration, timeout};
    assert_eq!(std::env::var("TEST_AUTH_SCHEMA").as_deref(), Ok("1"));
    let url = std::env::var("TEST_DATABASE_URL").unwrap();
    let pool = connect(Some(&url)).await.unwrap().unwrap();
    let stats = std::env::var("TEST_QUERY_COUNTS").as_deref() == Ok("1");
    if stats {
        sqlx::query("CREATE EXTENSION pg_stat_statements")
            .execute(&pool)
            .await
            .unwrap();
    }
    sqlx::raw_sql(include_str!("../src/framework/database/auth.sql"))
        .execute(&pool)
        .await
        .unwrap();
    let password = random().unwrap();
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO auth.users(username,password_hash) VALUES ('reader',$1) RETURNING id",
    )
    .bind(hash_password(&password).unwrap())
    .fetch_one(&pool)
    .await
    .unwrap();
    let auth = Auth::new(Some(pool.clone()), ROLES, vec![], 600).unwrap();
    let peer = Auth::new(Some(pool.clone()), ROLES, vec![], 600).unwrap();
    let ip = "127.0.0.1".parse().unwrap();
    let first = auth
        .login(ip, "reader".into(), password.clone(), None)
        .await
        .unwrap();
    let current = auth
        .login(ip, "reader".into(), password, Some(&first))
        .await
        .unwrap();
    assert_eq!(
        peer.resolve(&first).await.err(),
        Some(StatusCode::UNAUTHORIZED)
    );
    let user = peer.resolve(&current).await.unwrap();
    assert!(user.permissions.is_empty());
    assert_eq!(
        peer.sessions(id).await.unwrap(),
        std::slice::from_ref(&user.session_id)
    );
    assert_eq!(
        auth.revoke(id + 1, &user.session_id).await,
        Err(StatusCode::NOT_FOUND)
    );
    let mut listener = peer.listener().await.unwrap().unwrap();
    auth.set_roles(id, vec!["Customer".into(), "Manager".into()])
        .await
        .unwrap();
    let event = timeout(Duration::from_secs(3), listener.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.payload(), format!("user:{id}"));
    let changed = peer.resolve(&current).await.unwrap();
    assert!(changed.allows("stream.read") && changed.allows("users.read"));
    assert!(!changed.allows("users.manage"));
    sqlx::query(
        "DELETE FROM auth.role_permissions WHERE role='Customer' AND permission='stream.read'",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        timeout(Duration::from_secs(3), listener.recv())
            .await
            .unwrap()
            .unwrap()
            .payload(),
        "*"
    );
    assert!(!peer.resolve(&current).await.unwrap().allows("stream.read"));
    if stats {
        use axum::{body::Body, http::Request};
        use rust_axum_react::{app::App, framework::config::Config, router};
        use tower::ServiceExt;
        let bind = "127.0.0.1:3100".parse().unwrap();
        let service = router(App::configured(
            Config {
                bind,
                vite: None,
                demo_writes: false,
            },
            Some(pool.clone()),
            None,
            Some(peer),
            Default::default(),
        ));
        for (path, expected) in [("/api/products", 0), ("/api/auth/me", 20)] {
            sqlx::query("SELECT pg_stat_statements_reset()")
                .execute(&pool)
                .await
                .unwrap();
            let start = std::time::Instant::now();
            for _ in 0..20 {
                let req = Request::builder()
                    .uri(path)
                    .header("host", bind.to_string())
                    .header("cookie", format!("strata_session={current}"))
                    .body(Body::empty())
                    .unwrap();
                assert_eq!(service.clone().oneshot(req).await.unwrap().status(), 200);
            }
            let elapsed = start.elapsed();
            let calls: i64 = sqlx::query_scalar("SELECT COALESCE(sum(calls),0)::bigint FROM pg_stat_statements WHERE query LIKE '%FROM auth.%'").fetch_one(&pool).await.unwrap();
            println!("{path} 20 requests, {calls} auth queries, {elapsed:?}");
            assert_eq!(calls, expected);
        }
    }
    sqlx::query("UPDATE auth.users SET enabled=false WHERE id=$1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    assert!(auth.sessions(id).await.unwrap().is_empty());
    assert_eq!(
        auth.resolve(&current).await.err(),
        Some(StatusCode::UNAUTHORIZED)
    );
    drop(listener);
    pool.close().await;
}
