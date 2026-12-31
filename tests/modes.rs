//! Run the packaged service without a frontend toolchain, credentials or a DB.
//! A fresh sibling config exercises the real startup path for each mode.
use futures_util::{SinkExt, StreamExt};
use std::{
    fs,
    net::TcpListener,
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::sleep,
};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};

struct Running(Child, PathBuf);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
        let _ = fs::remove_file(self.1.join("config.json"));
        let _ = fs::remove_file(self.1.join(format!("site{}", std::env::consts::EXE_SUFFIX)));
        let _ = fs::remove_dir(&self.1);
    }
}

#[tokio::test]
async fn api_only_socket_only_and_both_have_no_html_dependency() {
    for (api, ws) in [(true, false), (false, true), (true, true)] {
        let dir = std::env::temp_dir().join(format!(
            "rust-axum-{}",
            rust_axum_react::framework::auth::random().unwrap()
        ));
        fs::create_dir(&dir).unwrap();
        let binary = dir.join(format!("site{}", std::env::consts::EXE_SUFFIX));
        let source = std::env::var_os("TEST_MODE_BIN")
            .unwrap_or_else(|| env!("CARGO_BIN_EXE_rust-axum-react").into());
        fs::copy(source, &binary).unwrap();
        let bind = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        fs::write(dir.join("config.json"),serde_json::json!({
            "port":bind.port(),"workerThreads":1,"html":false,"api":api,"webSockets":ws,"authentication":false
        }).to_string()).unwrap();
        let mut cmd = Command::new(&binary);
        cmd.current_dir(&dir)
            .env_remove("DATABASE_URL")
            .env_remove("FILE_TOKEN")
            .env_remove("FILE_ROOT")
            .env("AUTH_USERS", "unused")
            .env("AUTH_SESSION_SECONDS", "unused")
            .env("VITE_DEV", "unused")
            .env("PATH", "")
            .stdout(Stdio::null());
        if !api {
            cmd.env("FILE_TOKEN", "unused")
                .env("DATABASE_URL", "unused");
        }
        let mut running = Running(cmd.spawn().unwrap(), dir);
        for _ in 0..100 {
            if TcpStream::connect(bind).await.is_ok() {
                break;
            }
            assert!(running.0.try_wait().unwrap().is_none());
            sleep(Duration::from_millis(25)).await;
        }
        let get = async |path: &str| {
            let mut socket = TcpStream::connect(bind).await.unwrap();
            socket
                .write_all(
                    format!("GET {path} HTTP/1.1\r\nHost: {bind}\r\nConnection: close\r\n\r\n")
                        .as_bytes(),
                )
                .await
                .unwrap();
            let mut data = String::new();
            socket.read_to_string(&mut data).await.unwrap();
            assert!(!data.contains("<html"));
            data[9..12].parse::<u16>().unwrap()
        };
        for path in [
            "/",
            "/about",
            "/admin",
            "/live",
            "/login",
            "/favicon.svg",
            "/assets/site.js",
            "/api/auth/me",
            "/ws/account",
        ] {
            assert_eq!(get(path).await, 404, "{path}");
        }
        assert_eq!(get("/api/products").await, if api { 200 } else { 404 });
        if !ws {
            assert_eq!(get("/ws").await, 404);
            continue;
        }
        let connect = async |path: &str, cookie: &str| {
            let mut req = format!("ws://{bind}{path}").into_client_request().unwrap();
            req.headers_mut()
                .insert("origin", format!("http://{bind}").parse().unwrap());
            if !cookie.is_empty() {
                req.headers_mut().insert("cookie", cookie.parse().unwrap());
            }
            connect_async(req).await.unwrap()
        };
        let (mut echo, _) = connect("/ws", "").await;
        echo.send(Message::text("ping")).await.unwrap();
        assert_eq!(echo.next().await.unwrap().unwrap(), Message::text("ping"));
        let (mut public, _) = connect("/ws/public", "").await;
        assert!(public.next().await.unwrap().unwrap().is_text());
        let (mut private, reply) = connect("/ws/private", "").await;
        let cookie = reply.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap();
        assert_eq!(private.next().await.unwrap().unwrap(), Message::text("1"));
        private.send(Message::text("+1")).await.unwrap();
        assert_eq!(private.next().await.unwrap().unwrap(), Message::text("2"));
        let (mut tab, _) = connect("/ws/private", cookie).await;
        assert_eq!(tab.next().await.unwrap().unwrap(), Message::text("2"));
    }
}
