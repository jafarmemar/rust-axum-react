//! HTML routes and helpers shared between page families.
mod blog;
mod products;
mod workspace;

use super::State;
use crate::framework::{
    head::Head,
    rendering::{Meta, PageTemplate, View},
};
use askama::Template;
use axum::{
    Router,
    extract::State as Shared,
    http::{HeaderMap, StatusCode, header},
    response::Response,
    routing::get,
};
use workspace::workspace;

use std::borrow::Cow;

type Page = Result<Response, StatusCode>;

fn page_title<'a>(heading: &str, custom: Option<&'a str>) -> Cow<'a, str> {
    match custom.filter(|title| !title.trim().is_empty()) {
        Some(title) => Cow::Borrowed(title),
        None => Cow::Owned(format!("{heading} · Strata")),
    }
}

pub fn routes(app: &State) -> Router<State> {
    let mut routes = Router::new()
        .route("/", get(home))
        .route("/about", get(about))
        .merge(products::routes())
        .merge(blog::routes());
    if app.routes.api {
        routes = routes.merge(workspace("/workspace", "Public"));
    }
    if app.live.is_some() {
        routes = routes.route("/live", get(live));
    }
    if app.routes.api && app.auth.is_some() {
        routes = routes
            .merge(super::access::protect(
                workspace("/admin", "Admin"),
                app,
                Some("admin.access"),
            ))
            .merge(super::access::protect(
                workspace("/account", "Account"),
                app,
                Some("account.access"),
            ));
    }
    routes.fallback(missing)
}

#[derive(Template)]
#[template(path = "pages/home.html")]
struct Home {
    api: bool,
    live: bool,
    signed: bool,
}
impl PageTemplate for Home {}

async fn home(Shared(app): Shared<State>, view: View) -> Page {
    view.page(
        app.site()?,
        Meta {
            head: Head::EMPTY,
            section: "home",
            path: "/",
        },
        Home {
            api: app.routes.api,
            live: app.live.is_some(),
            signed: app.auth.is_some(),
        },
    )
}

#[derive(Template)]
#[template(path = "pages/about.html")]
struct About {
    api: bool,
    live: bool,
    signed: bool,
}
impl PageTemplate for About {
    const HEAD: Head<'static> = Head {
        title: Some("About · Strata"),
        names: &[(
            "description",
            "How the server, browser and build pipeline fit together.",
        )],
        ..Head::EMPTY
    };
}

async fn about(Shared(app): Shared<State>, view: View) -> Page {
    view.page(
        app.site()?,
        Meta {
            head: Head::EMPTY,
            section: "about",
            path: "/about",
        },
        About {
            api: app.routes.api,
            live: app.live.is_some(),
            signed: app.auth.is_some(),
        },
    )
}

#[derive(Template)]
#[template(path = "pages/live.html")]
struct Live;
impl PageTemplate for Live {}

async fn live(Shared(app): Shared<State>, view: View, headers: HeaderMap) -> Page {
    let mut response = view.page(
        app.site()?,
        Meta {
            head: Head {
                title: Some("WebSocket · Strata"),
                names: &[
                    (
                        "description",
                        "Compare a shared simulated price and private quantity updates over WebSockets.",
                    ),
                    ("robots", "noindex"),
                ],
                ..Head::EMPTY
            },
            section: "live",
            path: "/live",
        },
        Live,
    )?;
    if let (_, Some(cookie)) = app
        .live
        .as_ref()
        .ok_or(StatusCode::NOT_FOUND)?
        .start(&headers, view.origin.starts_with("https://"))?
    {
        response.headers_mut().insert(header::SET_COOKIE, cookie);
    }
    Ok(response)
}

async fn missing() -> StatusCode {
    StatusCode::NOT_FOUND
}
