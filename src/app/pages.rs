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
    extract::{Path, State as Shared},
    http::{HeaderMap, StatusCode, Uri, header},
    response::{Redirect, Response},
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

#[derive(Template)]
#[template(path = "pages/products.html")]
struct Products {
    items: Vec<Product>,
}
impl PageTemplate for Products {}

async fn products(Shared(app): Shared<State>, view: View) -> Page {
    view.page(
        &app.site,
        Meta {
            head: Head {
                title: Some("Products · Strata"),
                names: &[("description", "Browse a sample of the on-demand catalogue.")],
                ..Head::EMPTY
            },
            section: "products",
            path: "/products",
        },
        Products {
            items: Catalog::products(0, 6)?,
        },
    )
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
        return missing(Shared(app), view).await;
    }
    let namespace = if view.partial {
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
            let mut response = html(loaded.value);
            response
                .headers_mut()
                .insert("x-cache", loaded.status.parse().unwrap());
            Ok(response)
        }
        Err(StatusCode::NOT_FOUND) => missing(Shared(app), view).await,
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
        _ => return missing(Shared(app), view).await,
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

#[derive(Template)]
#[template(path = "pages/missing.html")]
struct Missing;
impl PageTemplate for Missing {
    const HEAD: Head<'static> = Head {
        title: Some("Page not found · Strata"),
        names: &[
            ("description", "The requested page does not exist."),
            ("robots", "noindex"),
        ],
        ..Head::EMPTY
    };
}

async fn missing(Shared(app): Shared<State>, view: View) -> Page {
    let mut response = view.page(
        &app.site,
        Meta {
            head: Head::EMPTY,
            section: "",
            path: "/404",
        },
        Missing,
    )?;
    *response.status_mut() = StatusCode::NOT_FOUND;
    response
        .headers_mut()
        .insert("x-robots-tag", "noindex".parse().unwrap());
    Ok(response)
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
