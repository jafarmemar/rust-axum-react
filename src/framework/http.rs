#[cfg(bundled_html)]
use super::{
    head::Head,
    rendering::{Meta, PageTemplate, Site, View},
};
use crate::app::State;
#[cfg(bundled_html)]
use askama::Template;
use axum::{
    Json,
    extract::{MatchedPath, Request, State as Shared},
    http::{HeaderMap, HeaderValue, StatusCode, header, uri::Authority},
    middleware::Next,
    response::{IntoResponse, Response},
};

pub fn csp(vite: Option<u16>) -> HeaderValue {
    let mut value = String::from(
        "default-src 'self'; base-uri 'none'; frame-ancestors 'none'; object-src 'none'; form-action 'self'",
    );
    if let Some(port) = vite {
        let base = format!("http://127.0.0.1:{port}");
        value.push_str(&format!("; script-src 'self' {base}; style-src 'self' 'unsafe-inline' {base}; connect-src 'self' {base} ws://127.0.0.1:{port}; font-src 'self' {base}; img-src 'self' {base} data:"));
    }
    value.parse().unwrap()
}

// The outer policy validates the authority and removes untrusted proxy input.
pub fn request_origin(headers: &HeaderMap) -> Result<String, StatusCode> {
    let bad = StatusCode::BAD_REQUEST;
    let host = headers
        .get(header::HOST)
        .ok_or(bad)?
        .to_str()
        .map_err(|_| bad)?;
    if host.len() > 260
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-:[]".contains(&b))
    {
        return Err(bad);
    }
    let authority = host.parse::<Authority>().map_err(|_| bad)?;
    if authority.host().is_empty() {
        return Err(bad);
    }
    let scheme = match headers.get("x-forwarded-proto") {
        None => "http",
        Some(s) if s == "http" => "http",
        Some(s) if s == "https" => "https",
        _ => return Err(bad),
    };
    Ok(format!("{scheme}://{authority}"))
}

pub fn same_origin(headers: &HeaderMap) -> bool {
    let mut origins = headers.get_all(header::ORIGIN).iter();
    matches!((origins.next(), origins.next(), request_origin(headers)),
        (Some(origin), None, Ok(expected)) if origin.as_bytes() == expected.as_bytes())
}

#[cfg(bundled_html)]
#[derive(Template)]
#[template(path = "errors/status.html")]
struct ErrorPage {
    code: u16,
    reason: &'static str,
    message: &'static str,
}

#[cfg(bundled_html)]
impl PageTemplate for ErrorPage {
    const HEAD: Head<'static> = Head {
        names: &[
            ("robots", "noindex"),
            ("description", "The requested page is unavailable."),
        ],
        ..Head::EMPTY
    };
}

#[cfg(bundled_html)]
fn html_error(site: &Site, view: View, status: StatusCode) -> Response {
    let reason = if status == StatusCode::NOT_FOUND {
        "Page not found"
    } else {
        status.canonical_reason().unwrap_or("Request failed")
    };
    let message = match status.as_u16() {
        400 => "Check the address and request parameters.",
        401 => "Please sign in to continue.",
        403 => "You do not have access to this page.",
        404 => "This address does not match an available page.",
        405 => "This request method is unavailable for this address.",
        413 => "The request exceeds the allowed size.",
        416 => "The requested file range is unavailable.",
        429 | 503 => "Please try again later.",
        _ => "The request could not be completed.",
    };
    let title = format!("{reason} · Strata");
    let mut response = view
        .page(
            site,
            Meta {
                section: "error",
                path: &format!("/{}", status.as_u16()),
                head: Head {
                    title: Some(&title),
                    ..Head::EMPTY
                },
            },
            ErrorPage {
                code: status.as_u16(),
                reason,
                message,
            },
        )
        .unwrap_or_else(|_| status.into_response());
    response
        .headers_mut()
        .insert("x-html-error", HeaderValue::from_static("true"));
    response
}

pub async fn policy(Shared(app): Shared<State>, mut req: Request, next: Next) -> Response {
    let remote = app.proxy.normalize(&mut req);
    if let Ok(ip) = remote
        && app.auth.is_some()
        && req.method() == "POST"
    {
        req.extensions_mut().insert(ip);
    }
    let accepted = remote.is_ok();
    let route = req.extensions().get::<MatchedPath>().cloned();
    let path = req.uri().path();
    let api = path == "/api" || path.starts_with("/api/");
    #[cfg(bundled_html)]
    let html = app.routes.html
        && !api
        && !matches!(
            path.split('/').nth(1),
            Some("ws" | "assets" | "images" | "favicon.svg" | "frontend-notices.txt")
        );
    #[cfg(bundled_html)]
    let context = html.then(|| {
        let headers = req.headers();
        let partial = headers.get("hx-request").is_some_and(|v| v == "true")
            && !headers
                .get("hx-history-restore-request")
                .is_some_and(|v| v == "true");
        (
            headers.get(header::HOST).filter(|_| accepted).cloned(),
            headers
                .get("x-forwarded-proto")
                .filter(|_| accepted)
                .cloned(),
            partial,
        )
    });
    let method = req.method().clone();
    let mut response = if accepted {
        next.run(req).await
    } else {
        StatusCode::BAD_REQUEST.into_response()
    };
    let status = response.status();
    if status.is_server_error() {
        tracing::error!(?route, %method, %status, "request failed");
    }
    if status.is_client_error() || status.is_server_error() {
        let mut original = response;
        if status == StatusCode::TOO_MANY_REQUESTS {
            original
                .headers_mut()
                .entry(header::RETRY_AFTER)
                .or_insert(HeaderValue::from_static("60"));
        }
        response = if api {
            Json(serde_json::json!({
                "error": status.canonical_reason().unwrap_or("Request failed"),
                "status": status.as_u16()
            }))
            .into_response()
        } else {
            status.into_response()
        };
        #[cfg(bundled_html)]
        if let (Some(site), Some((host, scheme, partial))) = (&app.site, context) {
            let mut headers = HeaderMap::new();
            if let Some(value) = host {
                headers.insert(header::HOST, value);
            }
            if let Some(value) = scheme {
                headers.insert("x-forwarded-proto", value);
            }
            let origin = request_origin(&headers).unwrap_or_else(|_| app.local_origin.clone());
            response = html_error(
                site,
                View {
                    origin,
                    partial,
                    product_slot: false,
                    batch: false,
                },
                status,
            );
        }
        *response.status_mut() = status;
        for key in [
            header::ALLOW,
            header::WWW_AUTHENTICATE,
            header::RETRY_AFTER,
            header::CONTENT_RANGE,
            header::ACCEPT_RANGES,
            header::UPGRADE,
            header::SEC_WEBSOCKET_VERSION,
        ] {
            for value in original.headers().get_all(&key) {
                response.headers_mut().append(key.clone(), value.clone());
            }
        }
        if status == StatusCode::UNAUTHORIZED {
            response
                .headers_mut()
                .entry(header::WWW_AUTHENTICATE)
                .or_insert(HeaderValue::from_static("Session"));
        }
        response
            .headers_mut()
            .insert("x-robots-tag", HeaderValue::from_static("noindex"));
        if method == "HEAD" {
            *response.body_mut() = axum::body::Body::empty();
        }
    }
    let headers = response.headers_mut();
    headers
        .entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-store"));
    headers.insert(header::CONTENT_SECURITY_POLICY, app.csp.clone());
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    response
}
