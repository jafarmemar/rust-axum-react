use super::{Head, Meta, PageTemplate, Shared, State, Template, View};
use super::{Page, page_title};
use crate::{
    app::{
        repository::MAX_MODULE,
        services::{Catalog, Product},
    },
    framework::{cache::Key, rendering::html},
};
use axum::{
    Router,
    extract::{Path, Query},
    http::{StatusCode, header},
    response::IntoResponse,
    routing::get,
};

pub(super) fn routes() -> Router<State> {
    Router::new()
        .route("/products", get(products))
        .route("/products/{slug}", get(product))
        .route("/images/{kind}/{number}", get(illustration))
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
#[template(path = "pages/products/index.html")]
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
        .filter(|&n| n <= MAX_MODULE)
        .ok_or(StatusCode::NOT_FOUND)?;
    let next = (offset + BATCH_SIZE <= MAX_MODULE).then_some(number + 1);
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
        app.site()?,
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
    if !matches!(kind.as_str(), "compact" | "module") || number > MAX_MODULE {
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
#[template(path = "pages/products/detail.html")]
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
    let catalog = app.catalog()?;
    let result = catalog
        .responses
        .get_or_try_init(key, || async {
            let product = Catalog::product(&slug).ok_or(StatusCode::NOT_FOUND)?;
            let settings = catalog.settings().await?;
            let title = page_title(&product.name, product.meta_title.as_deref());
            let description = format!(
                "{} from the {}. Try a React island on a server-rendered page.",
                product.name, settings.label
            );
            let path = format!("/products/{}", product.slug);
            let props = serde_json::json!({ "initial": product.number % 5 + 1 }).to_string();
            view.render(
                app.site()?,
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
