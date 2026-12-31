use super::head::{Head, ResolvedHead};
use super::{assets::Links, http::request_origin};
use askama::Template;
use axum::{
    body::Bytes,
    extract::FromRequestParts,
    http::{HeaderMap, StatusCode, header, request::Parts},
    response::{Html, IntoResponse, Response},
};

pub struct Site {
    pub api: bool,
    pub signed: bool,
    pub links: Links,
    pub defaults: Head<'static>,
}

pub struct View {
    pub origin: String,
    pub partial: bool,
    pub product_slot: bool,
    pub batch: bool,
}

impl<S: Send + Sync> FromRequestParts<S> for View {
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, StatusCode> {
        Self::from_headers(&parts.headers)
    }
}

impl View {
    pub fn from_headers(headers: &HeaderMap) -> Result<Self, StatusCode> {
        let yes = |key: &str| headers.get(key).is_some_and(|v| v == "true");
        let restore = yes("hx-history-restore-request");
        let partial = yes("hx-request") && !restore;
        Ok(Self {
            origin: request_origin(headers)?,
            partial,
            product_slot: (partial || restore)
                && headers.get("x-layout").is_some_and(|v| v == "products"),
            batch: partial && headers.get("x-batch").is_some_and(|v| v == "products"),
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

struct Document<'a, T: Template> {
    api: bool,
    signed: bool,
    version: &'static str,
    links: &'a Links,
    view: &'a View,
    section: &'a str,
    head: ResolvedHead<'a>,
    head_json: String,
    content: T,
}

#[derive(Template)]
#[template(path = "layouts/site.html")]
struct SiteLayout<'a, T: Template> {
    doc: Document<'a, T>,
}

#[derive(Template)]
#[template(path = "layouts/products.html")]
struct ProductsLayout<'a, T: Template> {
    doc: Document<'a, T>,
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
        let doc = Document {
            api: site.api,
            signed: site.signed,
            version: env!("CARGO_PKG_VERSION"),
            view: self,
            links: &site.links,
            section: meta.section,
            head,
            head_json,
            content,
        };
        if meta.section == "products" {
            ProductsLayout { doc }.render()
        } else {
            SiteLayout { doc }.render()
        }
        .map(Bytes::from)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    }

    pub fn page(
        &self,
        site: &Site,
        meta: Meta<'_>,
        content: impl PageTemplate,
    ) -> Result<Response, StatusCode> {
        let slot = self.product_slot && meta.section == "products";
        self.render(site, meta, content)
            .map(|bytes| html(bytes, slot))
    }
}

pub fn html(bytes: Bytes, slot: bool) -> Response {
    let mut response = (
        [(
            header::VARY,
            "HX-Request, HX-History-Restore-Request, X-Layout, X-Batch, X-Forwarded-Proto",
        )],
        Html(bytes),
    )
        .into_response();
    if slot {
        response
            .headers_mut()
            .insert("hx-retarget", "#products-outlet".parse().unwrap());
    }
    response
}
