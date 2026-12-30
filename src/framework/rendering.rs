use super::head::{Head, ResolvedHead};
use super::{assets::Links, http::request_origin};
use askama::Template;
use axum::{
    body::Bytes,
    extract::FromRequestParts,
    http::{StatusCode, header, request::Parts},
    response::{Html, IntoResponse, Response},
};

pub struct Site {
    pub links: Links,
    pub defaults: Head<'static>,
}

pub struct View {
    pub origin: String,
    pub partial: bool,
}

impl<S: Send + Sync> FromRequestParts<S> for View {
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, StatusCode> {
        let yes = |key: &str| parts.headers.get(key).is_some_and(|v| v == "true");
        Ok(Self {
            origin: request_origin(&parts.headers)?,
            partial: yes("hx-request") && !yes("hx-history-restore-request"),
        })
    }
}

pub struct Meta<'a> {
    pub head: Head<'a>,
    pub path: &'a str,
    pub section: &'a str,
}

pub trait PageTemplate: Template {
    const HEAD: Head<'static> = Head::EMPTY;
}

#[derive(Template)]
#[template(path = "layouts/site.html")]
struct Document<'a, T: Template> {
    version: &'static str,
    links: &'a Links,
    view: &'a View,
    section: &'a str,
    head: ResolvedHead<'a>,
    head_json: String,
    content: T,
}

impl View {
    pub fn render<T: PageTemplate>(
        &self,
        site: &Site,
        meta: Meta<'_>,
        content: T,
    ) -> Result<Bytes, StatusCode> {
        let canonical = format!("{}{}", self.origin, meta.path);
        let head = ResolvedHead::resolve(&canonical, &[site.defaults, T::HEAD, meta.head]);
        let head_json =
            serde_json::to_string(&head).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        Document {
            version: env!("CARGO_PKG_VERSION"),
            view: self,
            links: &site.links,
            section: meta.section,
            head,
            head_json,
            content,
        }
        .render()
        .map(Bytes::from)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    }

    pub fn page(
        &self,
        site: &Site,
        meta: Meta<'_>,
        content: impl PageTemplate,
    ) -> Result<Response, StatusCode> {
        self.render(site, meta, content).map(html)
    }
}

pub fn html(bytes: Bytes) -> Response {
    (
        [(
            header::VARY,
            "HX-Request, HX-History-Restore-Request, X-Forwarded-Proto",
        )],
        Html(bytes),
    )
        .into_response()
}
