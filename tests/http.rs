#![cfg(bundled_html)]
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{HeaderMap, Request, StatusCode},
};
use rust_axum_react::{app::App, framework::config::Config, router};
use rust_axum_react::{
    app::access::ROLES,
    framework::auth::{Auth, User, hash_password, random},
};
use tower::ServiceExt;

fn app(demo_writes: bool) -> Router {
    router(App::new(
        Config {
            bind: "127.0.0.1:3100".parse().unwrap(),
            vite: None,
            demo_writes,
        },
        None,
    ))
}

struct Reply(StatusCode, HeaderMap, Vec<u8>);
impl Reply {
    fn text(&self) -> &str {
        std::str::from_utf8(&self.2).unwrap()
    }
    fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.2).unwrap()
    }
}

async fn send(
    app: &Router,
    path: &str,
    method: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> Reply {
    let mut builder = Request::builder().method(method).uri(path);
    for &(key, value) in headers {
        builder = builder.header(key, value);
    }
    let mut req = builder.body(Body::from(body.to_owned())).unwrap();
    req.headers_mut()
        .entry("host")
        .or_insert("127.0.0.1:3100".parse().unwrap());
    let (parts, body) = app.clone().oneshot(req).await.unwrap().into_parts();
    Reply(
        parts.status,
        parts.headers,
        to_bytes(body, 1024 * 1024).await.unwrap().to_vec(),
    )
}

async fn get(app: &Router, path: &str, headers: &[(&str, &str)]) -> Reply {
    send(app, path, "GET", headers, "").await
}
const HX: &[(&str, &str)] = &[("hx-request", "true")];
const SLOT: &[(&str, &str)] = &[("hx-request", "true"), ("x-layout", "products")];
const PRODUCT: &str = "/products/module-1000000";

#[tokio::test]
async fn layouts_and_paginated_batches_are_distinct() {
    let server = app(false);
    for (headers, includes_tools) in [(&[][..], true), (HX, true), (SLOT, false)] {
        let r = get(&server, PRODUCT, headers).await;
        assert_eq!(r.1["x-cache"], "MISS");
        assert_eq!(r.text().contains("Catalogue tools"), includes_tools);
        assert_eq!(r.1.contains_key("hx-retarget"), !includes_tools);
        assert_eq!(get(&server, PRODUCT, headers).await.1["x-cache"], "HIT");
    }
    let url = "/products?page=2";
    let r = get(&server, url, &[]).await;
    assert!(
        r.text()
            .contains("<title>Products · Page 2 · Strata</title>")
    );
    assert!(r.text().contains("http://127.0.0.1:3100/products?page=2"));
    assert!(r.text().contains("rel=\"prev\""));
    let batch = &[("hx-request", "true"), ("x-batch", "products")];
    let r = get(&server, url, batch).await;
    assert!(!r.text().contains("data-head"));
    assert_eq!(r.text().matches("class=\"card\"").count(), 18);
    assert!(r.text().contains("/products?page=3"));
    let end = get(&server, "/products?page=55556", batch).await;
    assert!(end.text().contains("module-1000000"));
    assert!(!end.text().contains("rel=\"next\""));
    for url in [
        "/products?page=0",
        "/products?page=55557",
        "/products/missing",
        "/account/missing",
        "/admin/unknown",
        "/missing",
    ] {
        for headers in [&[][..], SLOT] {
            let r = get(&server, url, headers).await;
            assert_eq!(r.0, 404);
            assert_eq!(r.1["x-html-error"], "true");
            assert_eq!(r.1["x-robots-tag"], "noindex");
            assert!(r.text().contains("Page not found"));
            assert_eq!(r.text().contains("<!doctype html>"), headers.is_empty());
        }
    }
    assert_eq!(get(&server, "/products?page=bad", HX).await.0, 400);
    assert_eq!(get(&server, "/api/files/unknown", &[]).await.0, 404);
}

#[tokio::test]
async fn errors_hide_internal_details_and_keep_protocol_headers() {
    use axum::{middleware, routing::get as route};
    use rust_axum_react::framework::http::policy;
    let state = App::new(
        Config {
            bind: "127.0.0.1:3100".parse().unwrap(),
            vite: None,
            demo_writes: false,
        },
        None,
    );
    let server = Router::new()
        .route(
            "/error",
            route(|| async { (StatusCode::INTERNAL_SERVER_ERROR, "sensitive debug data") }),
        )
        .route(
            "/api/error",
            route(|| async {
                (
                    StatusCode::SERVICE_UNAVAILABLE,
                    [("Retry-After", "3")],
                    "sensitive debug data",
                )
            }),
        )
        .layer(middleware::from_fn_with_state(state, policy));
    let r = get(&server, "/error", HX).await;
    assert_eq!(r.0, 500);
    assert!(!r.text().contains("sensitive"));
    assert!(r.text().contains("Internal Server Error"));
    let r = get(&server, "/api/error", &[]).await;
    assert_eq!(r.0, 503);
    assert_eq!(r.1["retry-after"], "3");
    assert_eq!(r.json()["status"], 503);
    assert!(!r.text().contains("sensitive"));
}

#[tokio::test]
async fn dynamic_full_fragment_and_history_are_separate() {
    let server = app(false);
    let full = get(&server, PRODUCT, &[]).await;
    assert_eq!(full.0, 200);
    assert_eq!(full.1["x-cache"], "MISS");
    assert_eq!(full.1["cache-control"], "no-store");
    assert!(full.1["vary"].to_str().unwrap().contains("HX-Request"));
    assert!(
        full.1["content-security-policy"]
            .to_str()
            .unwrap()
            .contains("frame-ancestors 'none'")
    );
    assert!(
        !full.1["content-security-policy"]
            .to_str()
            .unwrap()
            .contains("unsafe-eval")
    );
    assert!(
        full.text()
            .contains("<title>Module 1000000 · Strata</title>")
    );
    assert!(
        full.text()
            .contains("http://127.0.0.1:3100/products/module-1000000")
    );
    let fragment = get(&server, PRODUCT, HX).await;
    assert_eq!(fragment.1["x-cache"], "MISS");
    assert!(!fragment.text().contains("<html"));
    assert!(fragment.text().contains("<h1>Module 1000000</h1>"));
    assert_eq!(get(&server, PRODUCT, HX).await.1["x-cache"], "HIT");
    let restored = get(
        &server,
        PRODUCT,
        &[
            ("hx-request", "true"),
            ("hx-history-restore-request", "true"),
        ],
    )
    .await;
    assert_eq!(restored.1["x-cache"], "HIT");
    assert_eq!(restored.2, full.2);
    let bind: std::net::SocketAddr = "127.0.0.1:3100".parse().unwrap();
    let app_state = App::configured(
        Config {
            bind,
            vite: None,
            demo_writes: false,
        },
        None,
        None,
        None,
        Default::default(),
    );
    let proxy_server = router(app_state).layer(axum::Extension(axum::extract::ConnectInfo(bind)));
    let proxy = get(
        &proxy_server,
        PRODUCT,
        &[("host", "site.example"), ("x-forwarded-proto", "https")],
    )
    .await;
    assert_eq!(proxy.1["x-cache"], "MISS");
    assert!(
        proxy
            .text()
            .contains("https://site.example/products/module-1000000")
    );
    assert!(!proxy.text().contains("127.0.0.1:3100"));
    assert_eq!(
        get(&server, PRODUCT, &[("host", "evil@example.com")])
            .await
            .0,
        400
    );
    assert_eq!(get(&app(false), PRODUCT, &[]).await.1["x-cache"], "MISS");
}

#[tokio::test]
async fn ssr_defaults_english_template_and_persian_override() {
    let server = app(false);
    let home = get(&server, "/", &[]).await;
    assert!(home.text().contains("<html>"));
    assert!(home.text().contains("<title>Strata</title>"));
    assert!(!home.1.contains_key("x-cache"));
    assert!(!home.text().contains("jsx-runtime"));
    let english = get(&server, "/blog/navigation", &[]).await;
    assert!(english.text().contains(r#"<html lang="en-US" dir="ltr">"#));
    let fa = get(&server, "/blog/fa", &[]).await;
    assert!(fa.text().contains(r#"<html lang="fa-IR" dir="rtl">"#));
    assert!(
        fa.text()
            .contains(r#"property="og:type" content="article""#)
    );
    assert!(fa.text().contains("یک قالب برای یک میلیون صفحه"));
    let live = get(&server, "/live", &[]).await;
    assert!(live.text().contains(r#"name="robots" content="noindex""#));
    assert_eq!(get(&server, "/blog", &[]).await.0, 308);
    for url in [
        "/blog/unknown",
        "/products/module-1000001",
        "/products/module-01",
        "/404",
    ] {
        let missing = get(&server, url, &[]).await;
        assert_eq!(missing.0, 404);
        assert!(missing.text().contains("Page not found"));
        assert!(!missing.1.contains_key("x-cache"));
        assert_eq!(missing.1["x-robots-tag"], "noindex");
    }
}

#[tokio::test]
async fn dynamic_titles_do_not_change_headings_or_api_fields() {
    let server = app(false);
    for (url, heading, title) in [
        (
            "/blog/navigation",
            "Following a link",
            "How internal links work · Strata",
        ),
        (
            "/products/module-42",
            "Module 42",
            "Module 42 specifications · Strata",
        ),
        ("/products/module-43", "Module 43", "Module 43 · Strata"),
    ] {
        let full = get(&server, url, &[]).await;
        assert!(full.text().contains(&format!("<title>{title}</title>")));
        assert!(
            full.text()
                .contains(&format!(r#"property="og:title" content="{title}""#))
        );
        for _ in 0..2 {
            let fragment = get(&server, url, HX).await;
            assert!(fragment.text().contains(&format!("<h1>{heading}</h1>")));
            assert!(fragment.text().contains(title));
            assert!(!fragment.text().contains("<title>"));
        }
    }
    let json = get(&server, "/api/products/module-42", &[]).await.json();
    assert!(json.get("meta_title").is_none());
}

#[tokio::test]
async fn independent_shells_only_match_their_own_prefixes() {
    let bind: std::net::SocketAddr = "127.0.0.1:3100".parse().unwrap();
    let password = random().unwrap();
    let users = vec![User {
        username: "test".into(),
        roles: vec!["Admin".into()],
        password_hash: hash_password(&password).unwrap(),
    }];
    let auth = Auth::new(None, ROLES, users, 3600).unwrap();
    let token = auth
        .login(bind.ip(), "test".into(), password, None)
        .await
        .unwrap();
    let cookie = format!("strata_session={token}");
    let server = router(App::configured(
        Config {
            bind,
            vite: None,
            demo_writes: false,
        },
        None,
        None,
        Some(auth),
        Default::default(),
    ));
    for base in ["/admin", "/account"] {
        for rest in ["", "/", "/settings", "/catalogue", "/files"] {
            let path = format!("{base}{rest}");
            assert_eq!(get(&server, &path, &[]).await.0, 303);
            let response = get(&server, &path, &[("cookie", &cookie)]).await;
            assert_eq!(response.0, 200);
            assert!(response.text().contains(&format!(r#"data-base="{base}""#)));
            assert!(response.text().contains("<!doctype html>"));
            assert!(
                response
                    .text()
                    .contains(r#"name="robots" content="noindex""#)
            );
            let fragment = get(
                &server,
                &path,
                &[("cookie", &cookie), ("hx-request", "true")],
            )
            .await;
            assert_eq!(fragment.0, 200);
            assert!(fragment.text().contains(&format!(r#"data-base="{base}""#)));
            assert!(
                fragment
                    .text()
                    .contains(r#"data-island="workspace" hx-disable hx-history="false""#)
            );
            assert!(!fragment.text().contains("<head>"));
            assert!(!fragment.text().contains("<script"));
            let restored = get(
                &server,
                &path,
                &[
                    ("cookie", &cookie),
                    ("hx-request", "true"),
                    ("hx-history-restore-request", "true"),
                ],
            )
            .await;
            assert_eq!(restored.text(), response.text());
        }
    }
    for path in [
        "/administrator",
        "/admin/nested/path",
        "/account/missing",
        "/ws/test",
        "/assets/bad.png",
        "/api/unknown",
        "/api",
    ] {
        let r = get(&server, path, &[]).await;
        assert_eq!(r.0, 404);
        assert!(!r.text().contains("data-base"));
    }
    assert_eq!(get(&server, "/ws", &[]).await.0, 400);
}

#[tokio::test]
async fn json_pagination_errors_and_limits() {
    let server = app(false);
    let response = get(&server, "/api/products?offset=999999&limit=5", &[]).await;
    assert_eq!(response.0, 200);
    assert_eq!(response.json().as_array().unwrap().len(), 2);
    assert_eq!(response.json()[1]["number"], 1000000);
    assert_eq!(
        get(&server, "/api/products/module-1000000", &[])
            .await
            .json(),
        response.json()[1]
    );
    assert!(!response.1.contains_key("x-cache"));
    for (url, method, status) in [
        ("/api/products?limit=0", "GET", 400),
        ("/api/products?offset=-1", "GET", 400),
        ("/api/products?limit=51", "GET", 400),
        ("/api/unknown", "GET", 404),
        ("/api/products", "POST", 405),
        ("/api/products/bad", "GET", 404),
        ("/api/settings", "PUT", 415),
    ] {
        let r = send(&server, url, method, &[], "").await;
        assert_eq!(r.0, status);
        assert_eq!(r.1["content-type"], "application/json");
        assert_eq!(r.json()["status"], status);
        assert_eq!(r.1["cache-control"], "no-store");
        if status == 405 {
            assert!(r.1.contains_key("allow"));
        }
    }
    let too_large = send(
        &server,
        "/api/settings",
        "PUT",
        &[
            ("content-length", "20000"),
            ("content-type", "application/json"),
        ],
        &"x".repeat(20000),
    )
    .await;
    assert_eq!(too_large.0, 413);
    assert_eq!(too_large.json()["status"], 413);
}

async fn update(server: &Router, origin: &str, label: &str) -> Reply {
    let body = serde_json::json!({"label": label}).to_string();
    send(
        server,
        "/api/settings",
        "PUT",
        &[("content-type", "application/json"), ("origin", origin)],
        &body,
    )
    .await
}

#[tokio::test]
async fn settings_write_validates_origin_then_invalidates_all_public_representations() {
    let origin = "http://127.0.0.1:3100";
    let url = "/api/settings";
    assert_eq!(update(&app(false), origin, "Off").await.0, 404);
    let server = app(true);
    for (path, headers) in [
        (url, &[][..]),
        (PRODUCT, &[][..]),
        (PRODUCT, HX),
        (PRODUCT, SLOT),
    ] {
        assert_eq!(get(&server, path, headers).await.1["x-cache"], "MISS");
        assert_eq!(get(&server, path, headers).await.1["x-cache"], "HIT");
    }
    assert_eq!(
        update(&server, "https://other.example", "Denied").await.0,
        403
    );
    assert_eq!(update(&server, origin, "  ").await.0, 422);
    assert_eq!(get(&server, url, &[]).await.1["x-cache"], "HIT");
    let label = r#"<script>alert("x")</script>"#;
    assert_eq!(update(&server, origin, label).await.0, 204);
    let changed = get(&server, url, &[]).await;
    assert_eq!(changed.1["x-cache"], "MISS");
    assert_eq!(changed.json()["label"], label);
    for headers in [&[][..], HX, SLOT] {
        let r = get(&server, PRODUCT, headers).await;
        assert_eq!(r.1["x-cache"], "MISS");
        assert!(!r.text().contains("<script>alert"));
        assert!(r.text().contains("alert("));
        assert_eq!(get(&server, PRODUCT, headers).await.1["x-cache"], "HIT");
    }
}

#[tokio::test]
async fn hashed_assets_support_compression_and_validation() {
    let server = app(false);
    let home = get(&server, "/", &[]).await;
    for (start, mime) in [
        (r#"<script type="module" src=""#, "text/javascript"),
        (r#"<link rel="stylesheet" href=""#, "text/css"),
    ] {
        let url = home
            .text()
            .split_once(start)
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap();
        assert!(url.starts_with("/assets/"));
        let asset = get(&server, url, &[("accept-encoding", "br, gzip")]).await;
        assert_eq!(asset.0, 200);
        assert!(asset.1["content-type"].to_str().unwrap().starts_with(mime));
        assert!(
            asset.1["cache-control"]
                .to_str()
                .unwrap()
                .contains("immutable")
        );
        assert_eq!(asset.1["vary"], "Accept-Encoding");
        assert_eq!(asset.1["content-encoding"], "gzip");
        assert_eq!(&asset.2[..2], &[0x1f, 0x8b]);
        let raw = get(&server, url, &[("accept-encoding", "gzip;q=0, *")]).await;
        assert!(!raw.1.contains_key("content-encoding"));
        assert!(raw.2.len() > asset.2.len());
        let again = get(
            &server,
            url,
            &[("if-none-match", asset.1["etag"].to_str().unwrap())],
        )
        .await;
        assert_eq!(again.0, 304);
        assert!(again.2.is_empty());
    }
}

#[tokio::test]
async fn independent_routes_without_a_database() {
    use rust_axum_react::framework::config::Routes;
    let bind = "127.0.0.1:3100".parse().unwrap();
    for bits in 1..16 {
        let routes = Routes {
            api: bits & 1 != 0,
            web_sockets: bits & 2 != 0,
            html: bits & 4 != 0,
        };
        let signed = bits & 8 != 0;
        let auth = signed.then(|| Auth::new(None, ROLES, vec![], 600).unwrap());
        let service = router(App::configured(
            Config {
                bind,
                vite: None,
                demo_writes: false,
            },
            None,
            None,
            auth,
            routes,
        ));
        for (path, enabled, status) in [
            ("/", routes.html, 200),
            ("/favicon.svg", routes.html, 200),
            ("/live", routes.html && routes.web_sockets, 200),
            ("/workspace", routes.html && routes.api, 200),
            ("/profile", routes.html && signed, 303),
            ("/login", routes.html && signed, 200),
            ("/admin", routes.html && routes.api && signed, 303),
            ("/api/products", routes.api, 200),
            ("/api/auth/me", routes.api && signed, 401),
            ("/api/admin/users", routes.api && signed, 401),
            ("/ws", routes.web_sockets, 400),
            ("/ws/account", routes.web_sockets && signed, 400),
        ] {
            let response = get(&service, path, &[]).await;
            assert_eq!(
                response.0,
                if enabled { status } else { 404 },
                "mask {bits} at {path}"
            );
            if !routes.html {
                assert!(!response.text().contains("<html"));
            }
            if path == "/" && routes.html {
                assert_eq!(
                    response.text().contains("href=\"/live\""),
                    routes.web_sockets
                );
                assert_eq!(
                    response.text().contains("href=\"/admin\""),
                    routes.api && signed
                );
                assert_eq!(
                    response.text().contains("href=\"/api/products\""),
                    routes.api
                );
            }
        }
    }
}

#[tokio::test]
async fn forwarding_requires_a_trusted_peer_and_unambiguous_values() {
    let bind: std::net::SocketAddr = "127.0.0.1:3100".parse().unwrap();
    let service = router(App::configured(
        Config {
            bind,
            vite: None,
            demo_writes: false,
        },
        None,
        None,
        None,
        Default::default(),
    ));
    let proxy = [(
        "forwarded",
        r#"for="[2001:db8::1]";proto=https;host="site.example""#,
    )];
    assert!(
        get(&service, "/", &proxy)
            .await
            .text()
            .contains("http://127.0.0.1:3100/")
    );
    let remote = service
        .clone()
        .layer(axum::Extension(axum::extract::ConnectInfo(
            "192.0.2.31:48001".parse::<std::net::SocketAddr>().unwrap(),
        )));
    let spoof = get(
        &remote,
        "/live",
        &[
            ("x-forwarded-proto", "https"),
            ("x-forwarded-host", "elsewhere.example"),
        ],
    )
    .await;
    assert_eq!(spoof.0, 200);
    assert!(!spoof.1["set-cookie"].to_str().unwrap().contains("Secure"));
    assert!(spoof.text().contains("http://127.0.0.1:3100/live"));
    let trusted = service.layer(axum::Extension(axum::extract::ConnectInfo(bind)));
    let tunnel = [
        ("host", "site.example"),
        ("x-forwarded-proto", "https"),
        ("x-forwarded-for", "198.51.100.45, 192.0.2.1"),
        ("cf-connecting-ip", "192.0.2.1"),
    ];
    let page = get(&trusted, "/live", &tunnel).await;
    assert_eq!(page.0, 200);
    assert!(page.text().contains("https://site.example/live"));
    assert!(page.1["set-cookie"].to_str().unwrap().contains("Secure"));
    assert!(
        get(&trusted, "/", &proxy)
            .await
            .text()
            .contains("https://site.example/")
    );
    for headers in [
        vec![("host", "evil.example")],
        vec![("x-forwarded-host", "evil.example")],
        vec![("x-forwarded-proto", "https,http")],
        vec![("forwarded", "proto=http"), ("x-forwarded-proto", "https")],
        vec![("x-real-ip", "127.0.0.1"), ("x-forwarded-for", "192.0.2.1")],
        vec![("host", "site.example"), ("host", "site.example")],
    ] {
        let result = get(&trusted, "/", &headers).await;
        assert_eq!(result.0, 400);
        assert!(!result.text().contains("evil.example"));
    }
}
