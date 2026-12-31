use super::{Head, Meta, PageTemplate, Shared, State, Template, View};
use super::{Page, page_title};
use crate::framework::head::Direction;
use axum::{Router, extract::Path, http::StatusCode, response::Redirect, routing::get};

pub(super) fn routes() -> Router<State> {
    Router::new()
        .route(
            "/blog",
            get(|| async { Redirect::permanent("/blog/on-demand") }),
        )
        .route("/blog/{slug}", get(article))
}

#[derive(Template)]
#[template(path = "pages/blog/article.html")]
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
        app.site()?,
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
