//! Configuration lue dans les variables d'environnement.

use std::time::Duration;

use anyhow::{Context, Result};

use crate::abi::normalize_address;
use crate::indexer::IndexerConfig;

#[derive(Debug, Clone)]
pub struct Config {
    pub rpc_url: String,
    pub chain_id: u64,
    pub database_url: String,
    pub listen: String,
    pub poll: Duration,
    pub indexer: IndexerConfig,
}

fn var(name: &str) -> Result<String> {
    std::env::var(name).with_context(|| format!("variable d'environnement {name} manquante"))
}

fn var_or<T: std::str::FromStr>(name: &str, default: T) -> Result<T> {
    match std::env::var(name) {
        Ok(v) => v
            .parse()
            .map_err(|_| anyhow::anyhow!("{name} : valeur invalide « {v} »")),
        Err(_) => Ok(default),
    }
}

impl Config {
    pub fn from_env() -> Result<Self> {
        Ok(Self {
            rpc_url: var("RPC_URL")?,
            chain_id: var_or("CHAIN_ID", 11_155_111)?,
            database_url: var_or("DATABASE_URL", "sqlite://data/indexeur.db".to_string())?,
            listen: var_or("LISTEN", "0.0.0.0:8080".to_string())?,
            poll: Duration::from_secs(var_or("POLL_SECONDS", 15)?),
            indexer: IndexerConfig {
                vault: normalize_address(&var("VAULT_ADDRESS")?)?,
                start_block: var_or("START_BLOCK", 0)?,
                confirmations: var_or("CONFIRMATIONS", 6)?,
                rewind_depth: var_or("REWIND_DEPTH", 64)?,
                batch_blocks: var_or("BATCH_BLOCKS", 2_000)?,
            },
        })
    }
}
