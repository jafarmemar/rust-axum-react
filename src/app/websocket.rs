use super::State;
use crate::framework::http::same_origin;
use axum::{
    extract::{
        State as Shared,
        ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade, close_code},
    },
    http::{HeaderMap, StatusCode},
    response::Response,
};
use futures_util::SinkExt;
use std::time::Duration;
use tokio::{sync::watch, time::timeout};

pub const MAX_SOCKETS: u32 = 256;
const LIMIT: usize = 16 * 1024;
const WRITE_TIMEOUT: Duration = Duration::from_secs(3);

pub async fn upgrade(
    Shared(app): Shared<State>,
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
            session(socket, shutdown).await;
        }))
}

async fn session(mut socket: WebSocket, mut shutdown: watch::Receiver<bool>) {
    // One receive followed by one bounded send. Slow peers cannot grow a send queue.
    let (code, reason) = loop {
        let incoming = tokio::select! {
            _ = shutdown.wait_for(|done| *done) => break (close_code::AWAY, "server stopping"),
            message = timeout(Duration::from_secs(60), socket.recv()) => message,
        };
        match incoming {
            Err(_) => break (close_code::AWAY, "idle timeout"),
            Ok(None) => return,
            Ok(Some(Ok(Message::Close(_)))) => {
                // Tungstenite queues the peer's close acknowledgement during recv.
                let _ = timeout(WRITE_TIMEOUT, socket.flush()).await;
                return;
            }
            Ok(Some(Err(_))) => {
                tracing::debug!("websocket read failed");
                return;
            }
            Ok(Some(Ok(message @ (Message::Text(_) | Message::Binary(_))))) => {
                if !matches!(
                    timeout(WRITE_TIMEOUT, socket.send(message)).await,
                    Ok(Ok(()))
                ) {
                    tracing::debug!("websocket write failed or timed out");
                    return;
                }
            }
            Ok(Some(Ok(Message::Pong(_) | Message::Ping(_)))) => {}
        }
    };
    let frame = CloseFrame {
        code,
        reason: reason.into(),
    };
    let _ = timeout(WRITE_TIMEOUT, socket.send(Message::Close(Some(frame)))).await;
}
