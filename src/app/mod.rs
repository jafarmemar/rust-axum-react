pub mod access;
pub mod api;
#[cfg(bundled_html)]
pub mod pages;
mod repository;
pub mod services;
pub mod websocket;

use crate::framework::config::Routes;
use crate::framework::transfers::Store;
#[cfg(bundled_html)]
use crate::framework::{assets::Links, head::Head, rendering::Site};
use crate::framework::{auth::Auth, config::Config, http, proxy::Proxy};
use axum::http::HeaderValue;
use sqlx::PgPool;
use std::sync::Arc;
use tokio::sync::watch;

pub type State = Arc<App>;

pub struct App {
    pub(crate) routes: Routes,
    pub auth: Option<Auth>,
    pub(crate) proxy: Proxy,
    pub(crate) files: Option<Arc<Store>>,
    pub(crate) catalog: Option<services::Catalog>,
    #[cfg(bundled_html)]
    pub(crate) site: Option<Site>,
    pub(crate) csp: HeaderValue,
    pub(crate) local_origin: String,
    pub(crate) demo_writes: bool,
    pub(crate) live: Option<websocket::Live>,
    pub(crate) shutdown: watch::Sender<bool>,
}

impl App {
    #[cfg(bundled_html)]
    pub(crate) fn site(&self) -> Result<&Site, axum::http::StatusCode> {
        self.site.as_ref().ok_or(axum::http::StatusCode::NOT_FOUND)
    }

    pub fn catalog(&self) -> Result<&services::Catalog, axum::http::StatusCode> {
        self.catalog
            .as_ref()
            .ok_or(axum::http::StatusCode::NOT_FOUND)
    }

    pub(crate) fn auth(&self) -> Result<&Auth, axum::http::StatusCode> {
        self.auth.as_ref().ok_or(axum::http::StatusCode::NOT_FOUND)
    }
    pub fn new(config: Config, pool: Option<PgPool>) -> State {
        Self::with_files(config, pool, None)
    }

    pub fn with_files(config: Config, pool: Option<PgPool>, files: Option<Arc<Store>>) -> State {
        let auth = Auth::new(pool.clone(), access::ROLES, Vec::new(), 3600).unwrap();
        Self::configured(config, pool, files, Some(auth), Routes::default())
    }

    pub fn configured(
        config: Config,
        pool: Option<PgPool>,
        files: Option<Arc<Store>>,
        auth: Option<Auth>,
        routes: Routes,
    ) -> State {
        #[cfg(bundled_html)]
        let signed = auth.is_some();
        Arc::new(Self {
            routes,
            auth,
            proxy: Proxy::new(config.bind),
            files,
            #[cfg(bundled_html)]
            site: routes.html.then(|| Site {
                api: routes.api,
                signed,
                links: Links::new(config.vite),
                defaults: Head {
                    title: Some("Strata"),
                    names: &[
                        (
                            "description",
                            "Explore a Rust web architecture with Axum, Askama, HTMX and React islands.",
                        ),
                        ("robots", "index,follow"),
                    ],
                    properties: &[("og:type", "website"), ("og:site_name", "Strata")],
                    ..Head::EMPTY
                },
            }),
            csp: http::csp(config.vite),
            local_origin: format!("http://{}", config.bind),
            demo_writes: config.demo_writes && pool.is_none() && config.bind.ip().is_loopback(),
            catalog: (routes.api || routes.html).then(|| services::Catalog::new(pool)),
            live: routes.web_sockets.then(websocket::Live::new),
            shutdown: watch::channel(false).0,
        })
    }
}
