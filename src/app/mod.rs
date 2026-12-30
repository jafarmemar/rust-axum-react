pub mod api;
mod live;
pub mod pages;
mod repository;
pub mod services;
pub mod websocket;

use crate::framework::transfers::Store;
use crate::framework::{assets::Links, config::Config, http};
use crate::framework::{head::Head, rendering::Site};
use axum::http::HeaderValue;
use sqlx::PgPool;
use std::sync::Arc;
use tokio::sync::{Semaphore, watch};

pub type State = Arc<App>;

pub struct App {
    pub(crate) files: Option<Arc<Store>>,
    pub catalog: services::Catalog,
    pub(crate) site: Site,
    pub(crate) csp: HeaderValue,
    pub(crate) local_origin: String,
    pub(crate) demo_writes: bool,
    pub(crate) sockets: Arc<Semaphore>,
    pub(crate) live: live::Live,
    pub(crate) shutdown: watch::Sender<bool>,
}

impl App {
    pub fn new(config: Config, pool: Option<PgPool>) -> State {
        Self::with_files(config, pool, None)
    }

    pub fn with_files(config: Config, pool: Option<PgPool>, files: Option<Arc<Store>>) -> State {
        Arc::new(Self {
            files,
            site: Site {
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
            },
            csp: http::csp(config.vite),
            local_origin: format!("http://{}", config.bind),
            demo_writes: config.demo_writes && pool.is_none(),
            catalog: services::Catalog::new(pool),
            sockets: Arc::new(Semaphore::new(websocket::MAX_SOCKETS as usize)),
            live: live::Live::new(),
            shutdown: watch::channel(false).0,
        })
    }
}
