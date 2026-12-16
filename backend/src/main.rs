use anyhow::Result;
use coffre_indexeur::api::{self, AppState};
use coffre_indexeur::chain::JsonRpc;
use coffre_indexeur::config::Config;
use coffre_indexeur::db;
use coffre_indexeur::indexer::Indexer;
use tracing::info;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let cfg = Config::from_env()?;
    if let Some(path) = cfg.database_url.strip_prefix("sqlite://") {
        if let Some(dir) = std::path::Path::new(path).parent() {
            std::fs::create_dir_all(dir)?;
        }
    }
    let pool = db::connect(&cfg.database_url).await?;

    let state = AppState {
        pool: pool.clone(),
        vault: cfg.indexer.vault.clone(),
        chain_id: cfg.chain_id,
    };
    let listener = tokio::net::TcpListener::bind(&cfg.listen).await?;
    info!(adresse = %cfg.listen, coffre = %cfg.indexer.vault, "API démarrée");

    let indexer = Indexer::new(
        JsonRpc::new(cfg.rpc_url.clone())?,
        pool,
        cfg.indexer.clone(),
    );
    let server = axum::serve(listener, api::router(state));

    tokio::select! {
        result = server => result?,
        () = indexer.run(cfg.poll) => {}
        _ = tokio::signal::ctrl_c() => info!("arrêt demandé"),
    }
    Ok(())
}
