//! Private administration routes. The group guard resolves the identity once.
use super::{Identity, Router, Shared, State, Status, protect};
use axum::{
    Extension, Json,
    extract::{Path, Request},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, put},
};
use serde::Deserialize;

pub(super) fn routes(app: &State) -> Router<State> {
    let admin = Router::new()
        .route(
            "/api/admin/users",
            get(users).route_layer(middleware::from_fn_with_state(
                "users.read",
                require_permission,
            )),
        )
        .route(
            "/api/admin/users/{id}/roles",
            put(set_roles).route_layer(middleware::from_fn_with_state(
                "users.manage",
                require_permission,
            )),
        );
    protect(admin, app, Some("admin.access"))
}

async fn require_permission(
    Shared(permission): Shared<&'static str>,
    req: Request,
    next: Next,
) -> Response {
    if req
        .extensions()
        .get::<Identity>()
        .is_some_and(|user| user.allows(permission))
    {
        next.run(req).await
    } else {
        Status::FORBIDDEN.into_response()
    }
}

async fn users(Shared(app): Shared<State>) -> Result<Json<Vec<(i64, String)>>, Status> {
    Ok(Json(app.auth()?.users().await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Grant {
    roles: Vec<String>,
}

async fn set_roles(
    Shared(app): Shared<State>,
    Extension(actor): Extension<Identity>,
    Path(id): Path<i64>,
    Json(grant): Json<Grant>,
) -> Result<Status, Status> {
    if actor.user_id == id {
        return Err(Status::FORBIDDEN);
    }
    app.auth()?.set_roles(id, grant.roles).await?;
    Ok(Status::NO_CONTENT)
}
