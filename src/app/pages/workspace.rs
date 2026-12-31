use super::{Head, Meta, PageTemplate, Shared, State, Template, View};
use axum::{
    Router,
    http::{StatusCode, Uri},
    routing::get,
};

#[derive(Template)]
#[template(path = "layouts/workspace.html")]
struct Shell {
    base: &'static str,
    title: &'static str,
    account: String,
}

impl PageTemplate for Shell {
    const HEAD: Head<'static> = Head {
        names: &[("robots", "noindex"), ("description", "Strata workspace")],
        ..Head::EMPTY
    };
}

pub(super) fn workspace(base: &'static str, title: &'static str) -> Router<State> {
    let handler =
        move |Shared(app): Shared<State>,
              view: View,
              uri: Uri,
              user: Option<axum::Extension<crate::framework::auth::Identity>>| async move {
            view.page(
                app.site()?,
                Meta {
                    path: uri.path(),
                    section: "workspace",
                    head: Head {
                        title: Some(&format!("{title} · Strata")),
                        ..Head::EMPTY
                    },
                },
                Shell {
                    base,
                    title,
                    account: serde_json::to_string(&user.map(|v| v.0))
                        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?,
                },
            )
        };
    let mut routes = Router::new();
    for suffix in ["", "/settings", "/catalogue", "/files"] {
        let path = format!("{base}{suffix}");
        routes = routes
            .route(&path, get(handler))
            .route(&format!("{path}/"), get(handler));
    }
    routes
}
