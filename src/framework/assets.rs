use axum::{
    Router,
    extract::Path,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};

struct Asset {
    name: &'static str,
    mime: &'static str,
    etag: &'static str,
    raw: &'static [u8],
    gzip: Option<&'static [u8]>,
}

include!(concat!(env!("OUT_DIR"), "/assets.rs"));

pub struct Links {
    pub css: String,
    pub site: String,
    pub client: Option<String>,
}

impl Links {
    pub fn new(vite: Option<u16>) -> Self {
        if let Some(port) = vite {
            let base = format!("http://127.0.0.1:{port}");
            Self {
                css: format!("{base}/frontend/styles/site.css?direct"),
                site: format!("{base}/frontend/site.js"),
                client: Some(format!("{base}/@vite/client")),
            }
        } else {
            Self {
                css: STYLE.into(),
                site: SITE.into(),
                client: None,
            }
        }
    }
}

fn accepts_gzip(headers: &HeaderMap) -> bool {
    let mut wildcard = false;
    for line in headers.get_all(header::ACCEPT_ENCODING) {
        for token in line.to_str().unwrap_or("").split(',') {
            let mut parts = token.split(';');
            let name = parts.next().unwrap().trim();
            let allowed = parts.all(|part| {
                part.trim()
                    .strip_prefix("q=")
                    .and_then(|q| q.parse::<f32>().ok())
                    .is_some_and(|q| q > 0. && q <= 1.)
            });
            if name.eq_ignore_ascii_case("gzip") {
                return allowed;
            }
            if name == "*" {
                wildcard = allowed;
            }
        }
    }
    wildcard
}

pub async fn serve(Path(name): Path<String>, headers: HeaderMap) -> Response {
    let Some(asset) = ASSETS.iter().find(|asset| asset.name == name) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let unchanged = headers.get_all(header::IF_NONE_MATCH).iter().any(|line| {
        line.to_str()
            .unwrap_or("")
            .split(',')
            .map(str::trim)
            .any(|tag| {
                tag == "*" || tag.trim_start_matches("W/") == asset.etag.trim_start_matches("W/")
            })
    });
    let gzip = asset.gzip.filter(|_| accepts_gzip(&headers));
    let mut response = if unchanged {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        gzip.unwrap_or(asset.raw).into_response()
    };
    let h = response.headers_mut();
    h.insert(header::CONTENT_TYPE, asset.mime.parse().unwrap());
    h.insert(header::ETAG, asset.etag.parse().unwrap());
    h.insert(
        header::CACHE_CONTROL,
        "public, max-age=31536000, immutable".parse().unwrap(),
    );
    h.insert(header::VARY, "Accept-Encoding".parse().unwrap());
    if gzip.is_some() {
        h.insert(header::CONTENT_ENCODING, "gzip".parse().unwrap());
    }
    response
}

pub fn routes<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/assets/{name}", get(serve))
        .route(
            "/images/stack.svg",
            get(|| async {
                (
                    [
                        ("content-type", "image/svg+xml"),
                        ("cache-control", "public, max-age=86400"),
                    ],
                    include_bytes!("../../frontend/styles/stack.svg").as_slice(),
                )
            }),
        )
        .route(
            "/frontend-notices.txt",
            get(|| async { include_str!(concat!(env!("OUT_DIR"), "/frontend-notices.txt")) }),
        )
        .route(
            "/favicon.svg",
            get(|| async {
                (
                    [
                        ("content-type", "image/svg+xml"),
                        ("cache-control", "public, max-age=3600"),
                    ],
                    include_str!("../../frontend/favicon.svg"),
                )
            }),
        )
}
