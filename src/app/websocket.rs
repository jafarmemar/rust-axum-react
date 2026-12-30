use super::{State, live::Session};
use crate::framework::http::same_origin;
use axum::{
    extract::{
        State as Shared,
        ws::{CloseFrame, Message, Utf8Bytes, WebSocket, WebSocketUpgrade, close_code},
    },
    http::{HeaderMap, StatusCode, Uri},
    response::Response,
};
use futures_util::SinkExt;
use std::time::Duration;
use tokio::{
    sync::watch,
    time::{Instant, sleep_until, timeout},
};

pub const MAX_SOCKETS: u32 = 256;
const LIMIT: usize = 16 * 1024;
const WRITE_TIMEOUT: Duration = Duration::from_secs(3);
const IDLE: Duration = Duration::from_secs(60);
const PING: Duration = Duration::from_secs(25);

enum Channel {
    Echo,
    Public(watch::Receiver<Utf8Bytes>),
    Private(Session, watch::Receiver<u32>),
}

impl Channel {
    fn open(app: &State, path: &str, headers: &HeaderMap) -> Result<Self, StatusCode> {
        match path {
            "/ws" => Ok(Self::Echo),
            "/ws/public" => {
                let mut prices = app.live.prices();
                prices.mark_changed();
                Ok(Self::Public(prices))
            }
            "/ws/private" => {
                let session = app.live.session(headers).ok_or(StatusCode::UNAUTHORIZED)?;
                let mut quantities = session.quantity.subscribe();
                quantities.mark_changed();
                Ok(Self::Private(session, quantities))
            }
            _ => Err(StatusCode::NOT_FOUND),
        }
    }

    async fn update(&mut self) -> Option<Message> {
        let value = match self {
            Self::Echo => std::future::pending().await,
            Self::Public(rx) => {
                rx.changed().await.ok()?;
                rx.borrow_and_update().clone()
            }
            Self::Private(_, rx) => {
                rx.changed().await.ok()?;
                rx.borrow_and_update().to_string().into()
            }
        };
        Some(Message::Text(value))
    }

    fn receive(&self, message: Message) -> Result<Option<Message>, ()> {
        match (self, message) {
            (Self::Echo, message) => Ok(Some(message)),
            (Self::Private(session, _), Message::Text(cmd)) => {
                let step = match cmd.as_str() {
                    "+1" => 1,
                    "-1" => -1,
                    _ => return Err(()),
                };
                session.quantity.send_if_modified(|value| {
                    let next = value.saturating_add_signed(step).min(9999);
                    let changed = next != *value;
                    *value = next;
                    changed
                });
                Ok(None)
            }
            _ => Err(()),
        }
    }
}

pub async fn upgrade(
    Shared(app): Shared<State>,
    uri: Uri,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Result<Response, StatusCode> {
    if !same_origin(&headers) {
        return Err(StatusCode::FORBIDDEN);
    }
    let permit = app
        .sockets
        .clone()
        .try_acquire_owned()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let channel = Channel::open(&app, uri.path(), &headers)?;
    let shutdown = app.shutdown.subscribe();
    Ok(ws
        .read_buffer_size(4096)
        .write_buffer_size(0)
        .max_write_buffer_size(LIMIT * 2)
        .max_message_size(LIMIT)
        .max_frame_size(LIMIT)
        .on_failed_upgrade(|_| tracing::debug!("websocket upgrade failed"))
        .on_upgrade(move |socket| async move {
            let _permit = permit;
            session(socket, shutdown, channel).await;
        }))
}

async fn session(mut socket: WebSocket, mut shutdown: watch::Receiver<bool>, mut channel: Channel) {
    let streaming = !matches!(channel, Channel::Echo);
    let mut idle = Instant::now() + IDLE;
    let mut ping = Instant::now() + PING;
    let (code, reason) = loop {
        let expires = match &channel {
            Channel::Private(session, _) => idle.min(session.expires),
            _ => idle,
        };
        let outgoing = tokio::select! {
            () = async { let _ = shutdown.wait_for(|done| *done).await; } => break (close_code::AWAY, "server stopping"),
            _ = sleep_until(expires) => break (close_code::AWAY, "session timeout"),
            _ = sleep_until(ping), if streaming => {
                ping = Instant::now() + PING;
                Message::Ping(Default::default())
            }
            update = channel.update() => match update {
                Some(message) => message,
                None => break (close_code::AWAY, "stream ended"),
            },
            incoming = socket.recv() => {
                idle = Instant::now() + IDLE;
                match incoming {
                    None | Some(Err(_)) => return,
                    Some(Ok(Message::Close(_))) => {
                        // Tungstenite queues the peer's close acknowledgement during recv.
                        let _ = timeout(WRITE_TIMEOUT, socket.flush()).await;
                        return;
                    }
                    Some(Ok(Message::Pong(_) | Message::Ping(_))) => continue,
                    Some(Ok(message)) => match channel.receive(message) {
                        Ok(Some(reply)) => reply,
                        Ok(None) => continue,
                        Err(()) => break (close_code::POLICY, "invalid command"),
                    },
                }
            }
        };
        // Each watch receiver keeps just the latest update while its peer is busy.
        if !matches!(
            timeout(WRITE_TIMEOUT, socket.send(outgoing)).await,
            Ok(Ok(()))
        ) {
            tracing::debug!("websocket write failed or timed out");
            return;
        }
    };
    let frame = CloseFrame {
        code,
        reason: reason.into(),
    };
    let _ = timeout(WRITE_TIMEOUT, socket.send(Message::Close(Some(frame)))).await;
}
