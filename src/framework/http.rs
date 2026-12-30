use crate::app::State;
use axum::{
    Json,
    extract::{MatchedPath, Request, State as Shared},
    http::{HeaderMap, HeaderValue, StatusCode, header, uri::Authority},
    middleware::Next,
    response::{IntoResponse, Response},
};
use std::time::Instant;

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

// Only exposed on loopback. A reverse proxy must overwrite Host and X-Forwarded-Proto.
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

pub async fn policy(Shared(app): Shared<State>, req: Request, next: Next) -> Response {
    let start = Instant::now();
    let route = req.extensions().get::<MatchedPath>().cloned();
    let path = req.uri().path();
    let api = path == "/api" || path.starts_with("/api/");
    let method = req.method().clone();
    let mut response = next.run(req).await;
    let status = response.status();
    if status.is_server_error() {
        tracing::error!(?route, %method, %status, "request failed");
    } else {
        tracing::debug!(?route, %method, %status, elapsed_us = start.elapsed().as_micros(), "request");
    }
    if api && (status.is_client_error() || status.is_server_error()) {
        // Normalize extractor, router and body-limit errors without exposing internals.
        let allow = response.headers().get(header::ALLOW).cloned();
        response = (
            status,
            Json(serde_json::json!({
                "error": status.canonical_reason().unwrap_or("Request failed"),
                "status": status.as_u16()
            })),
        )
            .into_response();
        if let Some(value) = allow {
            response.headers_mut().insert(header::ALLOW, value);
        }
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
