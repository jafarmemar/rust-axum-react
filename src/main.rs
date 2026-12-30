use rust_axum_react::{
    app::App,
    framework::{config::Config, database, transfers::Store},
    serve,
};
use tokio::{net::TcpListener, signal};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt().with_target(false).init();
    let Some((config, workers)) = Config::from_env()? else {
        return Ok(());
    };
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
        .block_on(run(config))
}

async fn run(config: Config) -> Result<(), Box<dyn std::error::Error>> {
    let files = Store::from_env()?;
    let database_url = std::env::var("DATABASE_URL");
    let url = match database_url.as_deref() {
        Ok(value) => Some(value),
        Err(std::env::VarError::NotPresent) => None,
        Err(_) => return Err("invalid DATABASE_URL encoding".into()),
    };
    let pool = database::connect(url)
        .await
        .map_err(|_| "PostgreSQL connection failed. Check DATABASE_URL and server availability.")?;
    let listener = TcpListener::bind(config.bind).await?;
    tracing::info!(address = %config.bind, postgres = pool.is_some(), "listening");
    serve(listener, App::with_files(config, pool, files), shutdown()).await?;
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
