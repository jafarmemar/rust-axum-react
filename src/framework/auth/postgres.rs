use super::{Identity, MAX_SESSIONS, Result, Session, Status, csrf};
use sqlx::PgPool;

fn unavailable(_: sqlx::Error) -> Status {
    Status::SERVICE_UNAVAILABLE
}

pub(super) async fn credentials(db: &PgPool, name: &str) -> Result<Option<(i64, String)>> {
    sqlx::query_as("SELECT id,password_hash FROM auth.users WHERE username=$1 AND enabled")
        .bind(name)
        .fetch_optional(db)
        .await
        .map_err(unavailable)
}

pub(super) async fn issue(
    db: &PgPool,
    session: Session,
    key: &[u8; 32],
    old: Option<&[u8; 32]>,
    verified_hash: &str,
) -> Result<()> {
    let mut tx = db.begin().await.map_err(unavailable)?;
    // Serialize concurrent logins for the same user and reject a disabled account.
    sqlx::query_scalar::<_, i64>(
        "SELECT id FROM auth.users WHERE id=$1 AND enabled AND password_hash=$2 FOR UPDATE",
    )
    .bind(session.user_id)
    .bind(verified_hash)
    .fetch_optional(&mut *tx)
    .await
    .map_err(unavailable)?
    .ok_or(Status::UNAUTHORIZED)?;
    sqlx::query("DELETE FROM auth.sessions WHERE digest=$1 OR id IN (
       SELECT id FROM auth.sessions WHERE user_id=$2 ORDER BY expires_at DESC,id OFFSET $3
    ) OR id IN (SELECT id FROM auth.sessions WHERE expires_at<=EXTRACT(EPOCH FROM now())::bigint LIMIT 32)")
        .bind(old.map(|key|key.as_slice())).bind(session.user_id).bind(MAX_SESSIONS as i64-1)
        .execute(&mut *tx).await.map_err(unavailable)?;
    sqlx::query("INSERT INTO auth.sessions(id,digest,user_id,expires_at) VALUES($1,$2,$3,$4)")
        .bind(session.id)
        .bind(key.as_slice())
        .bind(session.user_id)
        .bind(session.expires)
        .execute(&mut *tx)
        .await
        .map_err(unavailable)?;
    tx.commit().await.map_err(unavailable)
}

pub(super) async fn resolve(db: &PgPool, key: &[u8; 32], token: &str) -> Result<Identity> {
    let (user_id, username, session_id, expires_at, permissions) =
        sqlx::query_as::<_, (i64, String, String, i64, Vec<String>)>(
            "SELECT u.id,u.username,s.id,s.expires_at,
            ARRAY(SELECT DISTINCT rp.permission::text FROM auth.user_roles ur
              JOIN auth.role_permissions rp ON rp.role=ur.role WHERE ur.user_id=u.id ORDER BY 1)
         FROM auth.sessions s JOIN auth.users u ON u.id=s.user_id
         WHERE s.digest=$1 AND u.enabled AND s.expires_at>EXTRACT(EPOCH FROM now())",
        )
        .bind(key.as_slice())
        .fetch_optional(db)
        .await
        .map_err(unavailable)?
        .ok_or(Status::UNAUTHORIZED)?;
    Ok(Identity {
        user_id,
        username,
        session_id,
        expires_at,
        permissions,
        csrf: csrf(token),
    })
}

pub(super) async fn sessions(db: &PgPool, user: i64) -> Result<Vec<String>> {
    sqlx::query_scalar("SELECT id FROM auth.sessions WHERE user_id=$1 AND expires_at>EXTRACT(EPOCH FROM now()) ORDER BY expires_at DESC LIMIT $2")
        .bind(user).bind(MAX_SESSIONS as i64).fetch_all(db).await.map_err(unavailable)
}
pub(super) async fn revoke(db: &PgPool, user: i64, id: &str) -> Result<()> {
    let rows = sqlx::query("DELETE FROM auth.sessions WHERE id=$1 AND user_id=$2")
        .bind(id)
        .bind(user)
        .execute(db)
        .await
        .map_err(unavailable)?
        .rows_affected();
    if rows == 0 {
        return Err(Status::NOT_FOUND);
    }
    Ok(())
}
pub(super) async fn users(db: &PgPool) -> Result<Vec<(i64, String)>> {
    sqlx::query_as("SELECT id,username FROM auth.users WHERE enabled ORDER BY id LIMIT 100")
        .fetch_all(db)
        .await
        .map_err(unavailable)
}

pub(super) async fn set_roles(db: &PgPool, id: i64, roles: Vec<String>) -> Result<()> {
    let mut tx = db.begin().await.map_err(unavailable)?;
    sqlx::query_scalar::<_, i64>("SELECT id FROM auth.users WHERE id=$1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(unavailable)?
        .ok_or(Status::NOT_FOUND)?;
    sqlx::query("DELETE FROM auth.user_roles WHERE user_id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(unavailable)?;
    sqlx::query("INSERT INTO auth.user_roles(user_id,role) SELECT $1,unnest($2::text[])")
        .bind(id)
        .bind(roles)
        .execute(&mut *tx)
        .await
        .map_err(unavailable)?;
    tx.commit().await.map_err(unavailable)
}
