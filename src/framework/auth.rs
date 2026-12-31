//! Server-side sessions. Only protected routes load an identity.
//! PostgreSQL resolves the current grants in the same query as the session.
mod postgres;

use argon2::{
    Argon2, Params,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use axum::http::{HeaderMap, StatusCode as Status, header};
use ctutils::CtEq;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::{
    collections::HashMap,
    net::IpAddr,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{Semaphore, broadcast};

type Result<T> = std::result::Result<T, Status>;
pub type Roles = &'static [(&'static str, &'static [&'static str])];
const MAX_SESSIONS: usize = 16;
const WINDOW: Duration = Duration::from_secs(60);

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct User {
    pub username: String,
    pub password_hash: String,
    pub roles: Vec<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    pub user_id: i64,
    pub username: String,
    pub permissions: Vec<String>,
    pub session_id: String,
    pub expires_at: i64,
    pub csrf: String,
}

impl Identity {
    pub fn allows(&self, permission: &str) -> bool {
        self.permissions.iter().any(|key| key == permission)
    }
}

struct Session {
    user_id: i64,
    id: String,
    expires: i64,
}

#[derive(Default)]
struct Memory {
    users: Vec<User>,
    sessions: HashMap<[u8; 32], Session>,
}

pub struct Auth {
    pub(crate) pool: Option<PgPool>,
    memory: Mutex<Memory>,
    roles: Roles,
    pub ttl: u32,
    hashing: Arc<Semaphore>,
    attempts: Mutex<HashMap<IpAddr, (Instant, u32)>>,
    events: broadcast::Sender<String>,
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

pub fn random() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| Status::SERVICE_UNAVAILABLE)?;
    Ok(hex(bytes))
}

fn hex(bytes: [u8; 32]) -> String {
    format!(
        "{:032x}{:032x}",
        u128::from_be_bytes(bytes[..16].try_into().unwrap()),
        u128::from_be_bytes(bytes[16..].try_into().unwrap())
    )
}

pub fn csrf(token: &str) -> String {
    let digest = Sha256::new()
        .chain_update(b"csrf:")
        .chain_update(token.as_bytes())
        .finalize();
    hex(digest.into())
}

pub fn matches(expected: &str, provided: &str) -> bool {
    bool::from(expected.as_bytes().ct_eq(provided.as_bytes()))
}

pub fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut matches = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|line| line.to_str().ok())
        .flat_map(|line| line.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .filter(|(key, _)| *key == name);
    let value = matches.next()?.1;
    (matches.next().is_none() && value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit()))
        .then_some(value)
}

fn parse_hash(phc: &str) -> Option<PasswordHash> {
    let hash = PasswordHash::new(phc).ok()?;
    let params = Params::try_from(&hash).ok()?;
    (hash.algorithm.as_str() == "argon2id"
        && hash.version == Some(19)
        && params.m_cost() == Params::DEFAULT_M_COST
        && params.t_cost() == Params::DEFAULT_T_COST
        && params.p_cost() == 1
        && hash.salt.as_ref()?.len() >= 16
        && hash.hash.as_ref()?.len() == 32)
        .then_some(hash)
}

pub fn hash_password(password: &str) -> std::result::Result<String, &'static str> {
    if !(12..=256).contains(&password.len()) {
        return Err("password must be 12 to 256 bytes");
    }
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|phc| phc.to_string())
        .map_err(|_| "password hashing failed")
}

fn valid_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

impl Auth {
    pub fn new(
        pool: Option<PgPool>,
        roles: Roles,
        users: Vec<User>,
        ttl: u32,
    ) -> std::result::Result<Self, &'static str> {
        if !(1..=604800).contains(&ttl) {
            return Err("invalid session lifetime");
        }
        if pool.is_some() && !users.is_empty() {
            return Err("AUTH_USERS is only for in-memory mode");
        }
        let auth = Self {
            pool,
            roles,
            ttl,
            memory: Mutex::default(),
            hashing: Arc::new(Semaphore::new(
                std::thread::available_parallelism()
                    .map_or(1, usize::from)
                    .min(2),
            )),
            events: broadcast::channel(64).0,
            attempts: Mutex::default(),
        };
        if users.len() > 256
            || users.iter().enumerate().any(|(i, u)| {
                !valid_name(&u.username)
                    || parse_hash(&u.password_hash).is_none()
                    || !auth.valid_roles(&u.roles)
                    || users[..i].iter().any(|other| other.username == u.username)
            })
        {
            return Err("invalid AUTH_USERS entry");
        }
        auth.memory.lock().unwrap().users = users;
        Ok(auth)
    }

    fn valid_roles(&self, roles: &[String]) -> bool {
        roles.len() <= self.roles.len()
            && roles.iter().enumerate().all(|(i, role)| {
                self.roles.iter().any(|(name, _)| role == name) && !roles[..i].contains(role)
            })
    }

    // Only login attempts take this lock. The fixed window also bounds unknown names.
    fn admit(&self, ip: IpAddr) -> Result<()> {
        let mut map = self.attempts.lock().unwrap();
        if map.len() >= 4096 && !map.contains_key(&ip) {
            map.retain(|_, (since, _)| since.elapsed() < WINDOW);
            if map.len() >= 4096 {
                return Err(Status::TOO_MANY_REQUESTS);
            }
        }
        let entry = map.entry(ip).or_insert((Instant::now(), 0));
        if entry.0.elapsed() >= WINDOW {
            *entry = (Instant::now(), 0);
        }
        if entry.1 >= 10 {
            return Err(Status::TOO_MANY_REQUESTS);
        }
        entry.1 += 1;
        Ok(())
    }

    pub async fn login(
        &self,
        ip: IpAddr,
        name: String,
        password: String,
        previous: Option<&str>,
    ) -> Result<String> {
        self.admit(ip)?;
        if !valid_name(&name) || password.is_empty() || password.len() > 256 {
            return Err(Status::UNAUTHORIZED);
        }
        let permit = self
            .hashing
            .clone()
            .try_acquire_owned()
            .map_err(|_| Status::TOO_MANY_REQUESTS)?;
        let credentials = if let Some(db) = &self.pool {
            postgres::credentials(db, &name).await?
        } else {
            self.memory
                .lock()
                .unwrap()
                .users
                .iter()
                .enumerate()
                .find(|(_, u)| u.username == name)
                .map(|(i, u)| (i as i64 + 1, u.password_hash.clone()))
        };
        let (user_id, verified_hash) = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let algorithm = Argon2::default();
            if let Some((id, stored)) = credentials
                && let Some(phc) = parse_hash(&stored)
            {
                return algorithm
                    .verify_password(password.as_bytes(), &phc)
                    .is_ok()
                    .then_some((id, stored));
            }
            // Unknown users incur the same password work and return the same error.
            let _ = algorithm.hash_password(password.as_bytes());
            None
        })
        .await
        .map_err(|_| Status::SERVICE_UNAVAILABLE)?
        .ok_or(Status::UNAUTHORIZED)?;
        if let Some((_, count)) = self.attempts.lock().unwrap().get_mut(&ip) {
            *count = count.saturating_sub(1);
        }
        let token = random()?;
        let key: [u8; 32] = Sha256::digest(token.as_bytes()).into();
        let old = previous.map(|s| <[u8; 32]>::from(Sha256::digest(s.as_bytes())));
        let session = Session {
            user_id,
            id: random()?[..32].to_owned(),
            expires: now() + i64::from(self.ttl),
        };
        if let Some(db) = &self.pool {
            postgres::issue(db, session, &key, old.as_ref(), &verified_hash).await?;
        } else {
            let mut store = self.memory.lock().unwrap();
            if let Some(old) = old
                && let Some(removed) = store.sessions.remove(&old)
            {
                self.invalidate(removed.id);
            }
            let time = now();
            let own = store.sessions.iter().filter(|(_, s)| s.user_id == user_id);
            if own.clone().count() >= MAX_SESSIONS
                && let Some((&old, _)) = own.min_by_key(|(_, s)| s.expires)
                && let Some(removed) = store.sessions.remove(&old)
            {
                self.invalidate(removed.id);
            }
            if store.sessions.len() >= 1024 {
                store.sessions.retain(|_, s| s.expires > time);
                if store.sessions.len() >= 1024 {
                    return Err(Status::SERVICE_UNAVAILABLE);
                }
            }
            store.sessions.insert(key, session);
        }
        Ok(token)
    }

    pub async fn resolve(&self, token: &str) -> Result<Identity> {
        let key: [u8; 32] = Sha256::digest(token.as_bytes()).into();
        if let Some(db) = &self.pool {
            return postgres::resolve(db, &key, token).await;
        }
        let memory = self.memory.lock().unwrap();
        let session = memory
            .sessions
            .get(&key)
            .filter(|s| s.expires > now())
            .ok_or(Status::UNAUTHORIZED)?;
        let user = &memory.users[session.user_id as usize - 1];
        let mut permissions: Vec<String> = self
            .roles
            .iter()
            .filter(|(name, _)| user.roles.iter().any(|role| role == name))
            .flat_map(|(_, grants)| grants.iter().map(|p| p.to_string()))
            .collect();
        permissions.sort_unstable();
        permissions.dedup();
        Ok(Identity {
            user_id: session.user_id,
            username: user.username.clone(),
            permissions,
            session_id: session.id.clone(),
            expires_at: session.expires,
            csrf: csrf(token),
        })
    }

    pub async fn sessions(&self, user: i64) -> Result<Vec<String>> {
        if let Some(db) = &self.pool {
            return postgres::sessions(db, user).await;
        }
        let time = now();
        Ok(self
            .memory
            .lock()
            .unwrap()
            .sessions
            .values()
            .filter(|s| s.user_id == user && s.expires > time)
            .map(|s| s.id.clone())
            .collect())
    }

    pub async fn revoke(&self, user: i64, id: &str) -> Result<()> {
        if let Some(db) = &self.pool {
            postgres::revoke(db, user, id).await?;
        } else {
            let mut memory = self.memory.lock().unwrap();
            let before = memory.sessions.len();
            memory
                .sessions
                .retain(|_, s| s.user_id != user || s.id != id);
            if before == memory.sessions.len() {
                return Err(Status::NOT_FOUND);
            }
        }
        self.invalidate(id.to_owned());
        Ok(())
    }

    pub async fn users(&self) -> Result<Vec<(i64, String)>> {
        if let Some(db) = &self.pool {
            return postgres::users(db).await;
        }
        Ok(self
            .memory
            .lock()
            .unwrap()
            .users
            .iter()
            .enumerate()
            .take(100)
            .map(|(i, u)| (i as i64 + 1, u.username.clone()))
            .collect())
    }

    pub async fn set_roles(&self, id: i64, roles: Vec<String>) -> Result<()> {
        if !self.valid_roles(&roles) || id < 1 {
            return Err(Status::BAD_REQUEST);
        }
        if let Some(db) = &self.pool {
            postgres::set_roles(db, id, roles).await?;
        } else {
            let mut memory = self.memory.lock().unwrap();
            memory
                .users
                .get_mut((id - 1) as usize)
                .ok_or(Status::NOT_FOUND)?
                .roles = roles;
        }
        self.invalidate(format!("user:{id}"));
        Ok(())
    }

    fn invalidate(&self, event: String) {
        let _ = self.events.send(event);
    }

    pub fn subscribe(&self) -> broadcast::Receiver<String> {
        self.events.subscribe()
    }

    pub(crate) async fn listen(&self, mut listener: sqlx::postgres::PgListener) {
        loop {
            match listener.try_recv().await {
                Ok(Some(change)) => self.invalidate(change.payload().to_owned()),
                Ok(None) => self.invalidate("*".to_owned()),
                Err(_) => {
                    tracing::error!("session notification channel unavailable");
                    return;
                }
            }
        }
    }

    pub async fn listener(
        &self,
    ) -> std::result::Result<Option<sqlx::postgres::PgListener>, sqlx::Error> {
        let Some(pool) = &self.pool else {
            return Ok(None);
        };
        let mut listener = sqlx::postgres::PgListener::connect_with(pool).await?;
        listener.listen("auth_invalidated").await?;
        Ok(Some(listener))
    }
}
