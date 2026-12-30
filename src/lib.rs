pub mod app;
pub mod framework;

use app::{State, websocket::MAX_SOCKETS};
use axum::http::StatusCode;
use axum::{Router, middleware, routing::get};
use std::{io, time::Duration};
use tokio::{net::TcpListener, time::timeout};
use tower_http::{limit::RequestBodyLimitLayer, timeout::TimeoutLayer};

pub fn router(state: State) -> Router {
    Router::new()
        .merge(app::pages::routes())
        .nest("/api", app::api::routes())
        .route("/ws", get(app::websocket::upgrade))
        .route("/ws/public", get(app::websocket::upgrade))
        .route("/ws/private", get(app::websocket::upgrade))
        .route("/assets/{name}", get(framework::assets::serve))
        .route(
            "/images/stack.svg",
            get(|| async {
                (
                    [
                        ("content-type", "image/svg+xml"),
                        ("cache-control", "public, max-age=86400"),
                    ],
                    include_bytes!("../frontend/styles/stack.svg").as_slice(),
                )
            }),
        )
        .route(
            "/frontend-notices.txt",
            get(|| async { include_str!(concat!(env!("OUT_DIR"), "/frontend-notices.txt")) }),
        )
        .route(
            "/favicon.svg",
            get(|| async {
                (
                    [
                        ("content-type", "image/svg+xml"),
                        ("cache-control", "public, max-age=3600"),
                    ],
                    include_str!("../frontend/favicon.svg"),
                )
            }),
        )
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            Duration::from_secs(10),
        ))
        .layer(RequestBodyLimitLayer::new(16 * 1024))
        .merge(framework::transfers::routes(state.files.clone()))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            framework::http::policy,
        ))
        .with_state(state)
}

pub async fn serve(
    listener: TcpListener,
    state: State,
    stop: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    let shutdown = state.shutdown.clone();
    let server = axum::serve(listener, router(state.clone()))
        .with_graceful_shutdown(async move {
            let _ = shutdown.subscribe().wait_for(|done| *done).await;
        })
        .into_future();
    tokio::pin!(server);
    tokio::select! {
        result = &mut server => return result,
        () = stop => {},
        () = state.live.publish() => {},
    };
    state.shutdown.send_replace(true);
    tracing::info!("draining connections");
    timeout(Duration::from_secs(12), async {
        server.await?;
        // Upgrades outlive HTTP connections. Wait for all permits to return.
        let _all = state.sockets.acquire_many(MAX_SOCKETS).await.unwrap();
        if let Some(pool) = &state.catalog.pool {
            pool.close().await;
        }
        Ok(())
    })
    .await
    .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "shutdown deadline exceeded"))?
}
