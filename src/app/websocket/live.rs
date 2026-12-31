//! Small, process-local demo. Replace the session lookup with the application's
//! authenticated user identity when connecting this to real account data.
use axum::{
    extract::ws::Utf8Bytes,
    http::{HeaderMap, HeaderValue, StatusCode, header},
};
use std::{collections::HashMap, sync::Mutex, time::Duration};
use tokio::{
    sync::{Notify, watch},
    time::{Instant, sleep},
};

const MAX_SESSIONS: usize = 1024;
const SESSION_TTL: Duration = Duration::from_secs(3600);

#[derive(Clone)]
pub(crate) struct Session {
    pub quantity: watch::Sender<u32>,
    pub expires: Instant,
}

pub(crate) struct Live {
    pub(crate) sockets: std::sync::Arc<tokio::sync::Semaphore>,
    sessions: Mutex<HashMap<String, Session>>,
    price: watch::Sender<Utf8Bytes>,
    wake: Notify,
}

impl Live {
    pub(crate) fn new() -> Self {
        Self {
            sockets: std::sync::Arc::new(tokio::sync::Semaphore::new(super::MAX_SOCKETS as usize)),
            sessions: Mutex::new(HashMap::new()),
            price: watch::channel("12500".into()).0,
            wake: Notify::new(),
        }
    }

    pub(super) fn prices(&self) -> watch::Receiver<Utf8Bytes> {
        let rx = self.price.subscribe();
        self.wake.notify_one();
        rx
    }

    // One simulated source for the entire server. No timer runs without subscribers.
    pub(crate) async fn publish(&self) {
        let mut cents = 12500_u32;
        loop {
            self.wake.notified().await;
            while self.price.receiver_count() > 0 {
                tokio::select! {
                    _ = self.price.closed() => break,
                    _ = sleep(Duration::from_secs(1)) => {
                        cents = 12400 + (cents - 12400 + 17) % 201;
                        self.price.send_replace(cents.to_string().into());
                    }
                }
            }
        }
    }

    pub(super) fn session(&self, headers: &HeaderMap) -> Option<Session> {
        let mut tokens = headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|line| line.split(';'))
            .filter_map(|pair| pair.trim().strip_prefix("strata_live="));
        let token = tokens.next()?;
        if token.len() != 32 || tokens.next().is_some() {
            return None;
        }
        let sessions = self.sessions.lock().unwrap();
        sessions
            .get(token)
            .filter(|session| session.expires > Instant::now())
            .cloned()
    }

    pub(crate) fn start(
        &self,
        headers: &HeaderMap,
        https: bool,
    ) -> Result<(Session, Option<HeaderValue>), StatusCode> {
        if let Some(session) = self.session(headers) {
            return Ok((session, None));
        }

        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let token = format!("{:032x}", u128::from_ne_bytes(bytes));
        let secure = if https { "; Secure" } else { "" };
        let cookie = format!(
            "strata_live={token}; Path=/; Max-Age={}; HttpOnly; SameSite=Strict{secure}",
            SESSION_TTL.as_secs()
        );
        let mut header =
            HeaderValue::from_str(&cookie).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        header.set_sensitive(true);

        let mut sessions = self.sessions.lock().unwrap();
        if sessions.len() >= MAX_SESSIONS {
            // Evict only on insertion pressure. Active sessions keep their own channel.
            let oldest = sessions
                .iter()
                .filter(|(_, s)| s.quantity.receiver_count() == 0)
                .min_by_key(|(_, s)| s.expires)
                .map(|(key, _)| key.clone())
                .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
            sessions.remove(&oldest);
        }
        let session = Session {
            quantity: watch::channel(1).0,
            expires: Instant::now() + SESSION_TTL,
        };
        sessions.insert(token, session.clone());
        Ok((session, Some(header)))
    }
}
