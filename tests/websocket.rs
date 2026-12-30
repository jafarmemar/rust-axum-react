use futures_util::{SinkExt, StreamExt};
use rust_axum_react::{app::App, framework::config::Config, serve};
use tokio::{
    net::TcpListener,
    sync::oneshot,
    time::{Duration, timeout},
};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{Error, Message, client::IntoClientRequest, protocol::frame::coding::CloseCode},
};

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
