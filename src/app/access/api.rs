//! Login challenges and the signed-in user's session endpoints.
use super::{
    ClientIp, Credentials, HeaderMap, Identity, Response, Router, Shared, State, Status, auth,
    logout, protect, set_cookie, sign_in,
};
use axum::{
    Extension, Json,
    extract::Path,
    response::IntoResponse,
    routing::{delete, get, post},
};

pub(super) fn routes(app: &State) -> Router<State> {
    let signed = Router::new()
        .route(
            "/api/auth/me",
            get(|Extension(user): Extension<Identity>| async move { Json(user) }),
        )
        .route("/api/auth/logout", post(logout_api))
        .route("/api/auth/sessions", get(sessions))
        .route("/api/auth/sessions/{id}", delete(revoke));
    Router::new()
        .route("/api/auth/csrf", get(challenge))
        .route("/api/auth/login", post(login_api))
        .merge(protect(signed, app, None))
}

async fn challenge(h: HeaderMap) -> Result<Response, Status> {
    let key = auth::random()?;
    let mut res = Json(serde_json::json!({"csrf":auth::csrf(&key)})).into_response();
    set_cookie(&mut res, &h, true, &key, 600);
    Ok(res)
}

async fn login_api(
    Shared(app): Shared<State>,
    Extension(ip): Extension<ClientIp>,
    h: HeaderMap,
    Json(input): Json<Credentials>,
) -> Result<Response, Status> {
    sign_in(&app, ip, &h, input, false).await
}

async fn logout_api(
    Shared(app): Shared<State>,
    Extension(user): Extension<Identity>,
    h: HeaderMap,
) -> Result<Response, Status> {
    logout(&app, &user, &h, Status::NO_CONTENT.into_response()).await
}

async fn sessions(
    Shared(app): Shared<State>,
    Extension(user): Extension<Identity>,
) -> Result<Json<Vec<String>>, Status> {
    Ok(Json(app.auth()?.sessions(user.user_id).await?))
}
async fn revoke(
    Shared(app): Shared<State>,
    Extension(user): Extension<Identity>,
    Path(id): Path<String>,
    h: HeaderMap,
) -> Result<Response, Status> {
    if id == user.session_id {
        return logout(&app, &user, &h, Status::NO_CONTENT.into_response()).await;
    }
    app.auth()?.revoke(user.user_id, &id).await?;
    Ok(Status::NO_CONTENT.into_response())
}
