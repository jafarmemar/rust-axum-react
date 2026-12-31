use rust_axum_react::{
    app::{App, access::ROLES},
    framework::{
        auth::{Auth, hash_password},
        config::{Config, Startup},
        database,
        transfers::Store,
    },
    serve,
};
use tokio::{net::TcpListener, signal};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args_os().skip(1).eq(["--hash-password"]) {
        use std::io::Read;
        let mut line = String::new();
        std::io::stdin().take(259).read_to_string(&mut line)?;
        println!("{}", hash_password(line.trim_end_matches(['\r', '\n']))?);
        return Ok(());
    }
    use tracing_subscriber::{filter::Targets, prelude::*};
    let mut targets = Targets::new().with_target("rust_axum_react", tracing::Level::INFO);
    if std::env::var("TRACE_HTTP").as_deref() == Ok("1") {
        targets = targets.with_target("tower_http", tracing::Level::DEBUG);
    }
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::fmt::layer()
                .with_target(false)
                .with_filter(targets),
        )
        .init();
    let Some(startup) = Config::from_env()? else {
        return Ok(());
    };
    let workers = startup.workers;
    let available = std::thread::available_parallelism().map_or(1, usize::from);
    let active = workers.active(available);
    tracing::info!("Available logical CPUs: {available}");
    tracing::info!(
        "Configured worker threads: {}{}",
        workers.0,
        if workers.0 == 0 { " (Automatic)" } else { "" }
    );
    if workers.0 > available {
        tracing::warn!("workerThreads exceeds available logical CPUs, limiting Tokio to {active}");
    }
    tracing::info!("Active Tokio worker threads: {active}");
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(active)
        .enable_all()
        .build()?
        .block_on(run(startup))
}

async fn run(startup: Startup) -> Result<(), Box<dyn std::error::Error>> {
    let Startup {
        config,
        authentication,
        routes,
        ..
    } = startup;
    let files = if routes.api { Store::from_env()? } else { None };
    let database_url = if authentication || routes.html || routes.api {
        std::env::var("DATABASE_URL")
    } else {
        Err(std::env::VarError::NotPresent)
    };
    let url = match database_url.as_deref() {
        Ok(value) => Some(value),
        Err(std::env::VarError::NotPresent) => None,
        Err(_) => return Err("invalid DATABASE_URL encoding".into()),
    };
    let pool = database::connect(url)
        .await
        .map_err(|_| "PostgreSQL connection failed. Check DATABASE_URL and server availability.")?;
    let auth = if authentication {
        let users = match std::env::var("AUTH_USERS") {
            Ok(raw) => serde_json::from_str(&raw).map_err(|_| "invalid AUTH_USERS JSON")?,
            Err(std::env::VarError::NotPresent) => Vec::new(),
            Err(_) => return Err("invalid AUTH_USERS encoding".into()),
        };
        let ttl = std::env::var_os("AUTH_SESSION_SECONDS")
            .map(|v| {
                v.to_str()
                    .and_then(|v| v.parse().ok())
                    .ok_or("invalid AUTH_SESSION_SECONDS")
            })
            .transpose()?
            .unwrap_or(3600);
        Some(Auth::new(pool.clone(), ROLES, users, ttl)?)
    } else {
        None
    };
    let listener = TcpListener::bind(config.bind).await?;
    tracing::info!(address = %config.bind, postgres = pool.is_some(), authentication,html=routes.html,api=routes.api,web_sockets=routes.web_sockets, "listening");
    serve(
        listener,
        App::configured(config, pool, files, auth, routes),
        shutdown(),
    )
    .await?;
    Ok(())
}

async fn shutdown() {
    #[cfg(unix)]
    {
        let mut term =
            signal::unix::signal(signal::unix::SignalKind::terminate()).expect("SIGTERM");
        tokio::select! { _ = signal::ctrl_c() => {}, _ = term.recv() => {} }
    }
    #[cfg(not(unix))]
    signal::ctrl_c().await.expect("Ctrl+C");
}
