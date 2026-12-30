use super::{
    State,
    services::{Catalog, Product},
};
use crate::framework::{
    cache::Key,
    head::{Direction, Head},
    rendering::{Meta, PageTemplate, View, html},
};
use askama::Template;
use axum::{
    Router,
    extract::{Path, Query, State as Shared},
    http::{HeaderMap, StatusCode, Uri, header},
    response::{IntoResponse, Redirect, Response},
    routing::get,
};

use std::borrow::Cow;

type Page = Result<Response, StatusCode>;

fn page_title<'a>(heading: &str, custom: Option<&'a str>) -> Cow<'a, str> {
    match custom.filter(|title| !title.trim().is_empty()) {
        Some(title) => Cow::Borrowed(title),
        None => Cow::Owned(format!("{heading} · Strata")),
    }
}

pub fn routes() -> Router<State> {
    Router::new()
        .route("/", get(home))
        .route("/about", get(about))
        .route("/products", get(products))
        .route("/products/{slug}", get(product))
        .route("/blog/{slug}", get(article))
        .route(
            "/blog",
            get(|| async { Redirect::permanent("/blog/on-demand") }),
        )
        .route("/live", get(live))
        .route("/images/{kind}/{number}", get(illustration))
        .merge(workspace("/admin", "Admin"))
        .merge(workspace("/account", "Account"))
        .fallback(missing)
}

#[derive(Template)]
#[template(path = "pages/home.html")]
struct Home;
impl PageTemplate for Home {}

async fn home(Shared(app): Shared<State>, view: View) -> Page {
    view.page(
        &app.site,
        Meta {
            head: Head::EMPTY,
            section: "home",
            path: "/",
        },
        Home,
    )
}

#[derive(Template)]
#[template(path = "pages/about.html")]
struct About;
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
        &app.site,
        Meta {
            head: Head::EMPTY,
            section: "about",
            path: "/about",
        },
        About,
    )
}

const BATCH_SIZE: u32 = 18;

#[derive(serde::Deserialize)]
struct ProductQuery {
    page: Option<u32>,
}

#[derive(Template)]
#[template(path = "components/catalogue.html")]
struct Batch {
    items: Vec<Product>,
    next: Option<u32>,
    number: u32,
    initial: bool,
}

#[derive(Template)]
#[template(path = "pages/products.html")]
struct Products {
    batch: Batch,
    previous: Option<u32>,
}
impl PageTemplate for Products {}

async fn products(
    Shared(app): Shared<State>,
    view: View,
    Query(query): Query<ProductQuery>,
) -> Page {
    let number = query.page.unwrap_or(1);
    let offset = number
        .checked_sub(1)
        .and_then(|n| n.checked_mul(BATCH_SIZE))
        .filter(|&n| n <= super::repository::MAX_MODULE)
        .ok_or(StatusCode::NOT_FOUND)?;
    let next = (offset + BATCH_SIZE <= super::repository::MAX_MODULE).then_some(number + 1);
    let batch = Batch {
        items: Catalog::products(offset, BATCH_SIZE)?,
        next,
        number,
        initial: !view.batch,
    };
    if view.batch {
        return batch
            .render()
            .map(|markup| html(markup.into(), false))
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR);
    }
    let (path, title) = if number == 1 {
        ("/products".to_owned(), "Products · Strata".to_owned())
    } else {
        (
            format!("/products?page={number}"),
            format!("Products · Page {number} · Strata"),
        )
    };
    view.page(
        &app.site,
        Meta {
            head: Head {
                title: Some(&title),
                names: &[(
                    "description",
                    &format!(
                        "Explore catalogue page {number}, starting with {}.",
                        batch.items[0].name
                    ),
                )],
                ..Head::EMPTY
            },
            section: "products",
            path: &path,
        },
        Products {
            batch,
            previous: (number > 1).then_some(number - 1),
        },
    )
}

// Small vector illustrations for the virtual records. No raster processing or file lookup.
#[derive(Template)]
#[template(path = "components/module.svg", escape = "html")]
struct ModuleArt {
    number: u32,
    compact: bool,
}

async fn illustration(Path((kind, number)): Path<(String, u32)>) -> Page {
    if !matches!(kind.as_str(), "compact" | "module") || number > super::repository::MAX_MODULE {
        return Err(StatusCode::NOT_FOUND);
    }
    let svg = ModuleArt {
        number,
        compact: kind == "compact",
    }
    .render()
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok((
        [
            (header::CONTENT_TYPE, "image/svg+xml"),
            (header::CACHE_CONTROL, "public, max-age=86400"),
        ],
        svg,
    )
        .into_response())
}

#[derive(Template)]
#[template(path = "pages/product.html")]
struct Detail<'a> {
    product: &'a Product,
    label: &'a str,
    props: String,
}

impl PageTemplate for Detail<'_> {
    const HEAD: Head<'static> = Head {
        title: Some("Product · Strata"),
        properties: &[("og:type", "product")],
        ..Head::EMPTY
    };
}

async fn product(Shared(app): Shared<State>, view: View, Path(slug): Path<String>) -> Page {
    if slug.len() > 64 {
        return Err(StatusCode::NOT_FOUND);
    }
    let namespace = if view.product_slot {
        "html-products"
    } else if view.partial {
        "html-fragment"
    } else {
        "html"
    };
    let key = Key::new(
        namespace,
        "settings",
        format!("{}/products/{slug}", view.origin),
    );
    let result = app
        .catalog
        .responses
        .get_or_try_init(key, || async {
            let product = Catalog::product(&slug).ok_or(StatusCode::NOT_FOUND)?;
            let settings = app.catalog.settings().await?;
            let title = page_title(&product.name, product.meta_title.as_deref());
            let description = format!(
                "{} from the {}. Try a React island on a server-rendered page.",
                product.name, settings.label
            );
            let path = format!("/products/{}", product.slug);
            let props = serde_json::json!({ "initial": product.number % 5 + 1 }).to_string();
            view.render(
                &app.site,
                Meta {
                    head: Head {
                        title: Some(&title),
                        names: &[("description", &description)],
                        ..Head::EMPTY
                    },
                    section: "products",
                    path: &path,
                },
                Detail {
                    product: &product,
                    label: &settings.label,
                    props,
                },
            )
        })
        .await;
    match result {
        Ok(loaded) => {
            let mut response = html(loaded.value, view.product_slot);
            response
                .headers_mut()
                .insert("x-cache", loaded.status.parse().unwrap());
            Ok(response)
        }
        Err(status) => Err(status),
    }
}

#[derive(Template)]
#[template(path = "pages/article.html")]
struct Article<'a> {
    title: &'a str,
    meta_title: Option<&'a str>,
    summary: &'a str,
    text: &'a str,
    next: &'a str,
    persian: bool,
}

impl PageTemplate for Article<'_> {
    const HEAD: Head<'static> = Head {
        title: Some("Journal · Strata"),
        lang: Some("en-US"),
        dir: Some(Direction::Ltr),
        names: &[("author", "Strata")],
        properties: &[("og:type", "article")],
    };
}

async fn article(Shared(app): Shared<State>, view: View, Path(slug): Path<String>) -> Page {
    let article = match slug.as_str() {
        "on-demand" => Article {
            title: "One template, a million pages",
            meta_title: None,
            summary: "A new record can have a public URL as soon as it exists.",
            text: "Axum extracts a slug from the request. The catalogue looks up one record and Askama writes the HTML. Try changing the module number in a product URL. Each number from 1 to 1,000,000 uses the same template, with no build step in between.",
            next: "navigation",
            persian: false,
        },
        "navigation" => Article {
            title: "Following a link",
            meta_title: Some("How internal links work · Strata"),
            summary: "A regular anchor can carry two navigation experiences.",
            text: "Open a link in a new tab to receive a complete document. Follow the same link here and HTMX swaps the main region, leaving the header in place. On a product page, a small React root handles only the quantity control.",
            next: "on-demand",
            persian: false,
        },
        "fa" => Article {
            title: "یک قالب برای یک میلیون صفحه",
            meta_title: None,
            summary: "به محض ثبت یک محصول می‌توان صفحهٔ آن را نمایش داد.",
            text: "وقتی کاربر صفحه‌ای را باز می‌کند، سرور شناسهٔ محصول را از نشانی می‌خواند، فقط اطلاعات همان محصول را می‌گیرد و آن را در قالب مشترک قرار می‌دهد. برای دیدن نتیجه، شمارهٔ محصول را در نشانی تغییر دهید.",
            next: "on-demand",
            persian: true,
        },
        _ => return Err(StatusCode::NOT_FOUND),
    };
    view.page(
        &app.site,
        Meta {
            head: Head {
                title: Some(&page_title(article.title, article.meta_title)),
                lang: article.persian.then_some("fa-IR"),
                dir: article.persian.then_some(Direction::Rtl),
                names: &[("description", article.summary)],
                ..Head::EMPTY
            },
            section: "journal",
            path: &format!("/blog/{slug}"),
        },
        article,
    )
}

#[derive(Template)]
#[template(path = "pages/live.html")]
struct Live;
impl PageTemplate for Live {}

async fn live(Shared(app): Shared<State>, view: View, headers: HeaderMap) -> Page {
    let mut response = view.page(
        &app.site,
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
    if let Some(cookie) = app
        .live
        .cookie(&headers, view.origin.starts_with("https://"))?
    {
        response.headers_mut().insert(header::SET_COOKIE, cookie);
    }
    Ok(response)
}

async fn missing() -> StatusCode {
    StatusCode::NOT_FOUND
}

#[derive(Template)]
#[template(path = "layouts/app.html")]
struct Shell {
    base: &'static str,
    title: &'static str,
}

impl PageTemplate for Shell {
    const HEAD: Head<'static> = Head {
        names: &[("robots", "noindex"), ("description", "Strata workspace")],
        ..Head::EMPTY
    };
}

fn workspace(base: &'static str, title: &'static str) -> Router<State> {
    let handler = move |Shared(app): Shared<State>, view: View, uri: Uri| async move {
        let subpath = uri.path().strip_prefix(base).unwrap_or_default();
        if !matches!(
            subpath.trim_end_matches('/'),
            "" | "/settings" | "/catalogue" | "/files"
        ) {
            return Err(StatusCode::NOT_FOUND);
        }
        view.page(
            &app.site,
            Meta {
                path: uri.path(),
                section: "workspace",
                head: Head {
                    title: Some(&format!("{title} · Strata")),
                    ..Head::EMPTY
                },
            },
            Shell { base, title },
        )
    };
    Router::new()
        .route(base, get(handler))
        .route(&format!("{base}/"), get(handler))
        .route(&format!("{base}/{{*rest}}"), get(handler))
}
