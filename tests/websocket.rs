use axum::{body::Body, http::Request};
use futures_util::{SinkExt, StreamExt};
use rust_axum_react::{app::App, framework::config::Config, router, serve};
use tokio::{
    net::TcpListener,
    sync::oneshot,
    time::{Duration, timeout},
};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{Error, Message, client::IntoClientRequest, protocol::frame::coding::CloseCode},
};
use tower::ServiceExt;

#[tokio::test]
async fn origin_echo_limits_and_shutdown() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let bind = listener.local_addr().unwrap();
    let app = App::new(
        Config {
            bind,
            vite: None,
            demo_writes: false,
        },
        None,
    );
    let (stop, signal) = oneshot::channel();
    let server = tokio::spawn(serve(listener, app, async move { signal.await.unwrap() }));
    let request = |origin: Option<&str>| {
        let mut req = format!("ws://{bind}/ws").into_client_request().unwrap();
        if let Some(value) = origin {
            req.headers_mut().insert("origin", value.parse().unwrap());
        }
        req
    };
    for origin in [None, Some("http://attacker.example"), Some("null")] {
        assert!(
            matches!(connect_async(request(origin)).await, Err(Error::Http(r)) if r.status()==403)
        );
    }
    let connect = || connect_async(request(Some(&format!("http://{bind}"))));
    let (mut closing, _) = connect().await.unwrap();
    closing.close(None).await.unwrap();
    let acknowledgement = timeout(Duration::from_secs(2), closing.next())
        .await
        .unwrap();
    assert!(
        matches!(acknowledgement, Some(Ok(Message::Close(_)))),
        "{acknowledgement:?}"
    );
    let (mut client, _) = connect().await.unwrap();
    for message in [
        Message::text("hello"),
        Message::binary(vec![8; 16384]),
        Message::text("داده"),
    ] {
        client.send(message.clone()).await.unwrap();
        assert_eq!(client.next().await.unwrap().unwrap(), message);
    }
    let (mut large, _) = connect().await.unwrap();
    large.send(Message::binary(vec![1; 16385])).await.unwrap();
    assert!(matches!(
        timeout(Duration::from_secs(2), large.next()).await.unwrap(),
        None | Some(Err(_) | Ok(Message::Close(_)))
    ));
    stop.send(()).unwrap();
    let close = timeout(Duration::from_secs(2), client.next())
        .await
        .unwrap();
    assert!(
        matches!(close, Some(Ok(Message::Close(Some(frame)))) if frame.code == CloseCode::Away)
    );
    timeout(Duration::from_secs(3), server)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(connect().await.is_err());
}

#[tokio::test]
async fn public_broadcast_and_private_session_boundaries() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let bind = listener.local_addr().unwrap();
    let app = App::new(
        Config {
            bind,
            vite: None,
            demo_writes: false,
        },
        None,
    );
    let issue = async || {
        let request = Request::get("/live")
            .header("host", bind.to_string())
            .header("hx-request", "true")
            .header("x-forwarded-proto", "https")
            .body(Body::empty())
            .unwrap();
        let response = router(app.clone()).oneshot(request).await.unwrap();
        let header = response.headers()["set-cookie"].to_str().unwrap();
        assert!(
            header.contains("HttpOnly")
                && header.contains("SameSite=Strict")
                && header.contains("Secure")
        );
        assert_eq!(response.headers()["cache-control"], "no-store");
        header.split(';').next().unwrap().to_owned()
    };
    let first = issue().await;
    let other = issue().await;
    assert_ne!(first, other);
    let (stop, signal) = oneshot::channel();
    let server = tokio::spawn(serve(listener, app, async move { signal.await.unwrap() }));
    let request = |path: &str, cookie: &str| {
        let mut req = format!("ws://{bind}{path}").into_client_request().unwrap();
        req.headers_mut()
            .insert("origin", format!("http://{bind}").parse().unwrap());
        if !cookie.is_empty() {
            req.headers_mut().insert("cookie", cookie.parse().unwrap());
        }
        req
    };
    for cookie in ["", "strata_live=invalid", &format!("{first}; {other}")] {
        let result = connect_async(request("/ws/private?user=1", cookie)).await;
        assert!(matches!(result, Err(Error::Http(r)) if r.status()==401));
    }
    for path in ["/ws/public", "/ws/private"] {
        let mut req = request(path, &first);
        req.headers_mut().remove("origin");
        assert!(matches!(connect_async(req).await, Err(Error::Http(r)) if r.status()==403));
    }
    let connect =
        async |path: &str, cookie: &str| connect_async(request(path, cookie)).await.unwrap().0;
    let mut a = connect("/ws/public", "").await;
    let mut b = connect("/ws/public", &other).await;
    let mut tab = connect("/ws/private", &first).await;
    let mut sibling = connect("/ws/private", &first).await;
    let mut isolated = connect("/ws/private", &other).await;
    timeout(Duration::from_secs(5), async {
        let initial = a.next().await.unwrap().unwrap();
        assert_eq!(b.next().await.unwrap().unwrap(), initial);
        let tick = a.next().await.unwrap().unwrap();
        assert_ne!(tick, initial);
        assert_eq!(b.next().await.unwrap().unwrap(), tick);
        for socket in [&mut tab, &mut sibling, &mut isolated] {
            assert_eq!(socket.next().await.unwrap().unwrap(), Message::text("1"));
        }
        tab.send(Message::text("+1")).await.unwrap();
        for socket in [&mut tab, &mut sibling] {
            assert_eq!(socket.next().await.unwrap().unwrap(), Message::text("2"));
        }
        isolated.send(Message::text("-1")).await.unwrap();
        assert_eq!(isolated.next().await.unwrap().unwrap(), Message::text("0"));
        sibling.send(Message::text("+1")).await.unwrap();
        assert_eq!(tab.next().await.unwrap().unwrap(), Message::text("3"));
        for socket in [&mut a, &mut isolated] {
            socket.send(Message::text("set 999")).await.unwrap();
            assert!(matches!(socket.next().await, Some(Ok(Message::Close(Some(frame)))) if frame.code == CloseCode::Policy));
        }
    }).await.unwrap();
    stop.send(()).unwrap();
    timeout(Duration::from_secs(3), server)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}
