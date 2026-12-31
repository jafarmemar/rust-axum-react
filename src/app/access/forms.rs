use super::*;
use crate::framework::{
    head::Head,
    rendering::{Meta, PageTemplate, View},
};
use askama::Template;
use axum::{
    Extension, Form,
    extract::Query,
    routing::{get, post},
};

pub(super) fn routes(app: &State) -> Router<State> {
    let pages = Router::new()
        .route("/profile", get(profile))
        .route("/logout", post(logout_form));
    Router::new()
        .route("/login", get(login_page).post(login_form))
        .merge(protect(pages, app, None))
}

#[derive(Template)]
#[template(path = "pages/auth/login.html")]
struct Login<'a> {
    csrf: &'a str,
    next: &'a str,
}
impl PageTemplate for Login<'_> {
    const HEAD: Head<'static> = Head {
        title: Some("Sign in · Strata"),
        names: &[
            ("robots", "noindex"),
            ("description", "Sign in to your workspace."),
        ],
        ..Head::EMPTY
    };
}

#[derive(Deserialize)]
struct Destination {
    next: Option<String>,
}
async fn login_page(
    Shared(app): Shared<State>,
    view: View,
    h: HeaderMap,
    Query(query): Query<Destination>,
) -> Result<Response, Status> {
    let key = auth::random()?;
    let mut res = view.page(
        app.site()?,
        Meta {
            head: Head::EMPTY,
            section: "login",
            path: "/login",
        },
        Login {
            csrf: &auth::csrf(&key),
            next: destination(&app, query.next.as_deref()),
        },
    )?;
    set_cookie(&mut res, &h, true, &key, 600);
    Ok(res)
}

async fn login_form(
    Shared(app): Shared<State>,
    Extension(ip): Extension<ClientIp>,
    h: HeaderMap,
    Form(input): Form<Credentials>,
) -> Result<Response, Status> {
    sign_in(&app, ip, &h, input, true).await
}
#[derive(Template)]
#[template(path = "pages/auth/profile.html")]
struct Profile<'a> {
    api: bool,
    user: &'a Identity,
}
impl PageTemplate for Profile<'_> {
    const HEAD: Head<'static> = Head {
        title: Some("My profile · Strata"),
        names: &[
            ("robots", "noindex"),
            ("description", "Personal workspace access."),
        ],
        ..Head::EMPTY
    };
}

async fn profile(
    Shared(app): Shared<State>,
    view: View,
    Extension(user): Extension<Identity>,
) -> Result<Response, Status> {
    view.page(
        app.site()?,
        Meta {
            head: Head::EMPTY,
            section: "profile",
            path: "/profile",
        },
        Profile {
            user: &user,
            api: app.routes.api,
        },
    )
}

#[derive(Deserialize)]
struct Logout {
    csrf: String,
}
async fn logout_form(
    Shared(app): Shared<State>,
    Extension(user): Extension<Identity>,
    h: HeaderMap,
    Form(form): Form<Logout>,
) -> Result<Response, Status> {
    verify(&h, &user.csrf, Some(&form.csrf))?;
    logout(&app, &user, &h, Redirect::to("/").into_response()).await
}
