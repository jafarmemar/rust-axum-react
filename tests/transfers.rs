use axum::{
    Router,
    body::{Body, Bytes, to_bytes},
    http::{HeaderMap, Request, StatusCode},
};
use futures_util::stream;
use rust_axum_react::{
    app::App,
    framework::{
        config::Config,
        transfers::{Limits, Store},
    },
    router,
};
use std::{fs, path::PathBuf, time::Duration};
use tower::ServiceExt;

const FILES: &str = "/api/files";
const MULTIPART: (&str, &str) = ("content-type", "multipart/form-data; boundary=example");

struct Fixture {
    server: Router,
    dir: PathBuf,
    auth: String,
}

impl Fixture {
    fn new(limits: Limits) -> Self {
        let mut random = [0u8; 32];
        getrandom::fill(&mut random).unwrap();
        let token = random
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let dir = std::env::temp_dir().join(format!("axum-files-{}", &token[..12]));
        fs::create_dir(&dir).unwrap();
        let store = Store::new(dir.clone(), &token, limits).unwrap();
        let server = router(App::with_files(
            Config {
                bind: "127.0.0.1:3100".parse().unwrap(),
                vite: None,
                demo_writes: false,
            },
            None,
            Some(store),
        ));
        Self {
            server,
            dir,
            auth: format!("Bearer {token}"),
        }
    }

    async fn send(
        &self,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: impl Into<Body>,
    ) -> (StatusCode, HeaderMap, Bytes) {
        let mut req = Request::builder()
            .method(method)
            .uri(url)
            .header("host", "127.0.0.1:3100");
        if !headers.iter().any(|(key, _)| *key == "authorization") {
            req = req.header("authorization", &self.auth);
        }
        for &(name, val) in headers {
            req = req.header(name, val);
        }
        let (parts, body) = self
            .server
            .clone()
            .oneshot(req.body(body.into()).unwrap())
            .await
            .unwrap()
            .into_parts();
        let data = to_bytes(body, 65536).await.unwrap();
        if parts.status.is_client_error() || parts.status.is_server_error() {
            assert_eq!(parts.headers["content-type"], "application/json");
            if method != "HEAD" {
                assert_eq!(
                    serde_json::from_slice::<serde_json::Value>(&data).unwrap()["status"],
                    parts.status.as_u16()
                );
            }
        }
        (parts.status, parts.headers, data)
    }
    async fn empty(&self) {
        for _ in 0..100 {
            if fs::read_dir(&self.dir).unwrap().next().is_none() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("incomplete upload was left on disk")
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        for item in fs::read_dir(&self.dir).unwrap().flatten() {
            let _ = fs::remove_file(item.path());
        }
        let _ = fs::remove_dir(&self.dir);
    }
}

fn multipart(files: &[&str]) -> String {
    let mut body = String::new();
    for file in files {
        body.push_str(&format!("--example\r\nContent-Disposition: form-data; name=\"files\"; filename=\"../../same.txt\"\r\n\r\n{file}\r\n"));
    }
    body + "--example--\r\n"
}

#[tokio::test]
async fn authenticated_private_files_support_resume_and_safe_names() {
    let f = Fixture::new(Limits::default());
    let (status, h, _) = f
        .send(
            "POST",
            FILES,
            &[("authorization", "Bearer invalid")],
            "data",
        )
        .await;
    assert_eq!(status, 401);
    assert_eq!(h["www-authenticate"], "Bearer");
    assert_eq!(
        f.send("POST", FILES, &[("origin", "http://other.example")], "data")
            .await
            .0,
        403
    );
    for id in [
        "..%2fother.txt",
        "nonexistent.txt",
        "%5Cwindows",
        "00000000000000000000000000000000.exe",
    ] {
        assert_eq!(
            f.send("GET", &format!("{FILES}/{id}"), &[], "").await.0,
            404
        );
    }
    let (s, _, receipt) = f
        .send(
            "POST",
            FILES,
            &[("x-file-name", "../example.PDF")],
            "0123456789",
        )
        .await;
    assert_eq!(s, 201);
    let list = serde_json::from_slice::<serde_json::Value>(&receipt).unwrap();
    let id = list[0]["id"].as_str().unwrap();
    assert!(id.ends_with(".pdf") && id.len() == 36);
    assert_eq!(fs::read(f.dir.join(id)).unwrap(), b"0123456789");
    let url = format!("{FILES}/{id}");
    let (s, h, b) = f.send("HEAD", &url, &[("range", "bytes=1-")], "").await;
    assert_eq!(s, 200);
    assert!(b.is_empty());
    assert_eq!(h["content-length"], "10");
    assert_eq!(h["content-type"], "application/pdf");
    assert_eq!(h["accept-ranges"], "bytes");
    assert_eq!(h["cache-control"], "no-store");
    assert!(h["content-disposition"].to_str().unwrap().contains(id));
    let tag = h["etag"].to_str().unwrap();
    let (s, h, b) = f
        .send(
            "GET",
            &url,
            &[("range", "bytes=2-5"), ("if-range", tag)],
            "",
        )
        .await;
    assert_eq!(s, 206);
    assert_eq!(h["content-range"], "bytes 2-5/10");
    assert_eq!(h["content-length"], "4");
    assert_eq!(b, "2345");
    let (s, _, b) = f
        .send(
            "GET",
            &url,
            &[("range", "bytes=-3"), ("if-range", "\"old\"")],
            "",
        )
        .await;
    assert_eq!(s, 200);
    assert_eq!(b, "0123456789");
    for invalid in ["bytes=10-", "bytes=0-1,4-6", "bytes=bad"] {
        let (s, h, _) = f.send("GET", &url, &[("range", invalid)], "").await;
        assert_eq!(s, 416);
        assert_eq!(h["content-range"], "bytes */10");
    }
    assert_eq!(f.send("DELETE", &url, &[], "").await.0, 204);
    assert_eq!(f.send("GET", &url, &[], "").await.0, 404);
    f.empty().await;
}

#[tokio::test]
async fn multipart_rollback_size_quota_timeout_and_cleanup() {
    let f = Fixture::new(Limits {
        file_bytes: 6,
        body_bytes: 350,
        disk_bytes: 8,
        batch: 2,
        stored_files: 4,
        idle: Duration::from_millis(100),
        ..Limits::default()
    });
    for (headers, data, status) in [
        (vec![], "1234567".into(), 413),
        (vec![("content-length", "1")], "1234567".into(), 413),
        (vec![("content-length", "2")], "1".into(), 400),
        (vec![MULTIPART], multipart(&["a", "1234567"]), 413),
        (vec![MULTIPART], multipart(&["a", "b", "c"]), 413),
        (vec![MULTIPART], multipart(&["12345", "6789"]), 507),
        (vec![MULTIPART], multipart(&["1"]) + &"x".repeat(400), 413),
        (
            vec![MULTIPART],
            multipart(&["a", "b"])
                .trim_end_matches("--example--\r\n")
                .to_owned(),
            400,
        ),
    ] {
        let length = data.len();
        assert_eq!(
            f.send("POST", FILES, &headers, data).await.0,
            status,
            "length {length} headers {headers:?}"
        );
        f.empty().await;
    }
    let hanging = Body::from_stream(stream::pending::<Result<Bytes, std::io::Error>>());
    assert_eq!(f.send("POST", FILES, &[], hanging).await.0, 408);
    f.empty().await;
    let (s, _, data) = f
        .send("POST", FILES, &[MULTIPART], multipart(&["one", "two"]))
        .await;
    assert_eq!(s, 201);
    let list = serde_json::from_slice::<serde_json::Value>(&data).unwrap();
    assert_ne!(list[0]["id"], list[1]["id"]);
    for (entry, body) in list.as_array().unwrap().iter().zip(["one", "two"]) {
        let id = entry["id"].as_str().unwrap();
        assert_eq!(fs::read_to_string(f.dir.join(id)).unwrap(), body);
        assert_eq!(
            f.send("DELETE", &format!("{FILES}/{id}"), &[], "").await.0,
            204
        );
    }
    f.empty().await;
}
