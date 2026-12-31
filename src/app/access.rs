mod admin;
mod api;
#[cfg(bundled_html)]
mod forms;

use super::State;
use crate::framework::{
    auth::{self, Identity, Roles},
    http::same_origin,
    proxy::ClientIp,
};
use axum::{
    Json, Router,
    extract::{Request, State as Shared},
    http::{HeaderMap, HeaderValue, StatusCode as Status, header},
    middleware::{self, Next},
    response::{IntoResponse, Redirect, Response},
};
use serde::Deserialize;

pub const ROLES: Roles = &[
    (
        "Admin",
        &[
            "account.access",
            "admin.access",
            "users.read",
            "users.manage",
            "stream.read",
        ],
    ),
    ("Manager", &["admin.access", "users.read"]),
    ("Customer", &["account.access", "stream.read"]),
];

pub fn routes(app: &State) -> Router<State> {
    if app.auth.is_none() {
        return Router::new();
    }
    let routes = Router::new();
    #[cfg(bundled_html)]
    let routes = if app.routes.html {
        forms::routes(app)
    } else {
        routes
    };
    if app.routes.api {
        routes.merge(api::routes(app)).merge(admin::routes(app))
    } else {
        routes
    }
}

// Each protected route belongs to exactly one group. Per-method checks reuse
// the identity extension and never resolve the session a second time.
pub(super) fn protect(
    routes: Router<State>,
    app: &State,
    grant: Option<&'static str>,
) -> Router<State> {
    routes.route_layer(middleware::from_fn_with_state((app.clone(), grant), guard))
}

fn name(headers: &HeaderMap, login: bool) -> &'static str {
    match (
        headers
            .get("x-forwarded-proto")
            .is_some_and(|v| v == "https"),
        login,
    ) {
        (true, true) => "__Host-strata_login",
        (true, false) => "__Host-strata_session",
        (false, true) => "strata_login",
        (false, false) => "strata_session",
    }
}

fn set_cookie(res: &mut Response, h: &HeaderMap, login: bool, value: &str, age: u32) {
    let name = name(h, login);
    let secure = if name.starts_with("__Host-") {
        "; Secure"
    } else {
        ""
    };
    let mut value = HeaderValue::from_str(&format!(
        "{name}={value}; Path=/; Max-Age={age}; HttpOnly; SameSite=Lax{secure}"
    ))
    .unwrap();
    value.set_sensitive(true);
    res.headers_mut().append(header::SET_COOKIE, value);
}

pub(super) async fn identity(app: &State, h: &HeaderMap) -> Result<Identity, Status> {
    let token = auth::cookie(h, name(h, false)).ok_or(Status::UNAUTHORIZED)?;
    app.auth()?.resolve(token).await
}

fn verify(h: &HeaderMap, expected: &str, form: Option<&str>) -> Result<(), Status> {
    let mut tokens = h.get_all("x-csrf-token").iter();
    let value = match tokens.next() {
        Some(value) => value.to_str().ok(),
        None => form,
    };
    if !same_origin(h)
        || tokens.next().is_some()
        || !value.is_some_and(|v| auth::matches(expected, v))
    {
        return Err(Status::FORBIDDEN);
    }
    Ok(())
}

async fn guard(
    Shared((app, grant)): Shared<(State, Option<&'static str>)>,
    mut req: Request,
    next: Next,
) -> Result<Response, Status> {
    let uri = req.uri();
    let user = match identity(&app, req.headers()).await {
        Ok(user) => user,
        Err(Status::UNAUTHORIZED) if !uri.path().starts_with("/api/") => {
            let destination = uri.path_and_query().map_or("/", |v| v.as_str());
            let next = percent_encoding::utf8_percent_encode(
                destination,
                percent_encoding::NON_ALPHANUMERIC,
            );
            return Ok(Redirect::to(&format!("/login?next={next}")).into_response());
        }
        Err(status) => return Err(status),
    };
    if grant.is_some_and(|permission| !user.allows(permission)) {
        return Err(Status::FORBIDDEN);
    }
    // The native /logout form validates its hidden field after extraction.
    if !req.method().is_safe() && uri.path() != "/logout" {
        verify(req.headers(), &user.csrf, None)?;
    }
    req.extensions_mut().insert(user);
    Ok(next.run(req).await)
}

fn destination<'a>(app: &State, value: Option<&'a str>) -> &'a str {
    if !app.routes.api {
        return "/profile";
    }
    value
        .filter(|v| {
            v.len() <= 1024
                && v.is_ascii()
                && !v
                    .bytes()
                    .any(|b| b.is_ascii_control() || b == b'\\' || b == b' ' || b == b'#')
                && matches!(
                    v.split('?').next().unwrap_or("").trim_end_matches('/'),
                    "/profile"
                        | "/admin"
                        | "/admin/settings"
                        | "/admin/catalogue"
                        | "/admin/files"
                        | "/account"
                        | "/account/settings"
                        | "/account/catalogue"
                        | "/account/files"
                )
        })
        .unwrap_or("/profile")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Credentials {
    username: String,
    password: String,
    csrf: Option<String>,
    next: Option<String>,
}

async fn sign_in(
    app: &State,
    ip: ClientIp,
    h: &HeaderMap,
    input: Credentials,
    form: bool,
) -> Result<Response, Status> {
    let seed = auth::cookie(h, name(h, true)).ok_or(Status::FORBIDDEN)?;
    verify(h, &auth::csrf(seed), input.csrf.as_deref())?;
    let previous = auth::cookie(h, name(h, false));
    let token = app
        .auth()?
        .login(ip.0, input.username, input.password, previous)
        .await?;
    let mut res = if form {
        Redirect::to(destination(app, input.next.as_deref())).into_response()
    } else {
        Json(serde_json::json!({"csrf":auth::csrf(&token)})).into_response()
    };
    set_cookie(&mut res, h, false, &token, app.auth()?.ttl);
    set_cookie(&mut res, h, true, "", 0);
    Ok(res)
}

async fn logout(
    app: &State,
    user: &Identity,
    h: &HeaderMap,
    mut res: Response,
) -> Result<Response, Status> {
    app.auth()?.revoke(user.user_id, &user.session_id).await?;
    set_cookie(&mut res, h, false, "", 0);
    Ok(res)
}
