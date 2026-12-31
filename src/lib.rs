pub mod app;
pub mod framework;

use app::{State, websocket::MAX_SOCKETS};
use axum::http::StatusCode;
use axum::{Router, middleware};
use std::{io, time::Duration};
use tokio::{net::TcpListener, time::timeout};
use tower_http::{limit::RequestBodyLimitLayer, timeout::TimeoutLayer};

pub fn router(state: State) -> Router {
    let mut routes = Router::new();
    if state.live.is_some() {
        routes = routes.merge(app::websocket::routes(&state));
    }
    if state.routes.api {
        routes = routes.nest("/api", app::api::routes());
    }
    #[cfg(bundled_html)]
    if state.routes.html {
        routes = routes
            .merge(app::pages::routes(&state))
            .merge(framework::assets::routes());
    }
    routes = routes
        .merge(app::access::routes(&state))
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            Duration::from_secs(10),
        ))
        .layer(RequestBodyLimitLayer::new(16 * 1024));
    if state.routes.api {
        routes = routes.merge(framework::transfers::routes(state.files.clone()));
    }
    // Use only route templates in tracing. The default URI can contain secrets.
    if tracing::enabled!(target: "tower_http", tracing::Level::DEBUG) {
        routes = routes.layer(
            tower_http::trace::TraceLayer::new_for_http()
                .make_span_with(|req: &axum::extract::Request| {
                    tracing::debug_span!(target: "tower_http", "request", method = %req.method(),
                        route = ?req.extensions().get::<axum::extract::MatchedPath>())
                })
                .on_request(())
                .on_failure(()),
        );
    }
    routes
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
    let changes = match (&state.live, &state.auth) {
        (Some(_), Some(auth)) => auth
            .listener()
            .await
            .map_err(|_| io::Error::other("session notifications unavailable"))?,
        _ => None,
    };
    let server = axum::serve(
        listener,
        router(state.clone()).into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        let _ = shutdown.subscribe().wait_for(|done| *done).await;
    })
    .into_future();
    tokio::pin!(server);
    tokio::select! {
        result = &mut server => return result,
        () = stop => {},
        () = async {
            if let Some(live) = &state.live { live.publish().await; }
        }, if state.live.is_some() => {},
        () = async {
            if let (Some(auth), Some(listener)) = (&state.auth, changes) { auth.listen(listener).await; }
        }, if changes.is_some() => return Err(io::Error::other("session notifications ended")),
    };
    state.shutdown.send_replace(true);
    tracing::info!("draining connections");
    timeout(Duration::from_secs(12), async {
        server.await?;
        // Upgrades outlive HTTP connections. Wait for all permits to return.
        if let Some(live) = &state.live {
            let _all = live.sockets.acquire_many(MAX_SOCKETS).await.unwrap();
        }
        if let Some(pool) = state
            .catalog
            .as_ref()
            .and_then(|catalog| catalog.pool.as_ref())
            .or_else(|| state.auth.as_ref()?.pool.as_ref())
        {
            pool.close().await;
        }
        Ok(())
    })
    .await
    .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "shutdown deadline exceeded"))?
}
