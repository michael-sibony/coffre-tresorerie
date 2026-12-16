//! Accès à la blockchain : un trait pour l'indexeur et son implémentation JSON-RPC.

use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::abi::{decode_hex, parse_quantity};

/// Journal d'événement tel que renvoyé par `eth_getLogs`, déjà converti.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawLog {
    pub address: String,
    pub topics: Vec<String>,
    pub data: String,
    pub block_number: u64,
    pub block_hash: String,
    pub tx_hash: String,
    pub log_index: u64,
    pub removed: bool,
}

#[derive(Debug, Clone)]
pub struct LogFilter {
    pub address: String,
    /// Sujets acceptés en position 0 (OU logique).
    pub topics0: Vec<String>,
    pub from_block: u64,
    pub to_block: u64,
}

/// Ce dont l'indexeur a besoin de la chaîne. Les futurs sont `Send` pour tourner dans tokio.
pub trait Chain: Send + Sync {
    fn block_number(&self) -> impl Future<Output = Result<u64>> + Send;
    fn block_hash(&self, number: u64) -> impl Future<Output = Result<Option<String>>> + Send;
    fn logs(&self, filter: &LogFilter) -> impl Future<Output = Result<Vec<RawLog>>> + Send;
    /// `eth_call` sur le dernier bloc ; `data` est l'appel encodé en hexadécimal sans préfixe.
    fn call(&self, to: &str, data: &str) -> impl Future<Output = Result<Vec<u8>>> + Send;
}

pub struct JsonRpc {
    url: String,
    http: reqwest::Client,
    next_id: AtomicU64,
}

#[derive(Deserialize)]
struct RpcError {
    code: i64,
    message: String,
}

#[derive(Deserialize)]
struct RpcResponse {
    #[serde(default)]
    result: Option<Value>,
    #[serde(default)]
    error: Option<RpcError>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireLog {
    address: String,
    topics: Vec<String>,
    data: String,
    block_number: Option<String>,
    block_hash: Option<String>,
    transaction_hash: Option<String>,
    log_index: Option<String>,
    #[serde(default)]
    removed: bool,
}

#[derive(Deserialize)]
struct WireBlock {
    hash: Option<String>,
}

impl JsonRpc {
    pub fn new(url: impl Into<String>) -> Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .user_agent("coffre-indexeur/0.1")
            .build()?;
        Ok(Self {
            url: url.into(),
            http,
            next_id: AtomicU64::new(1),
        })
    }

    async fn request(&self, method: &str, params: Value) -> Result<Value> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let body = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let response: RpcResponse = self
            .http
            .post(&self.url)
            .json(&body)
            .send()
            .await
            .with_context(|| format!("appel {method}"))?
            .error_for_status()?
            .json()
            .await
            .with_context(|| format!("réponse {method}"))?;
        if let Some(err) = response.error {
            return Err(anyhow!("{method} : {} (code {})", err.message, err.code));
        }
        Ok(response.result.unwrap_or(Value::Null))
    }
}

impl TryFrom<WireLog> for RawLog {
    type Error = anyhow::Error;

    fn try_from(w: WireLog) -> Result<Self> {
        let missing = |field: &str| anyhow!("journal sans {field} (bloc en attente ?)");
        Ok(Self {
            address: w.address.to_ascii_lowercase(),
            topics: w
                .topics
                .into_iter()
                .map(|t| t.to_ascii_lowercase())
                .collect(),
            data: w.data,
            block_number: parse_quantity(
                &w.block_number.ok_or_else(|| missing("numéro de bloc"))?,
            )?,
            block_hash: w
                .block_hash
                .ok_or_else(|| missing("hash de bloc"))?
                .to_ascii_lowercase(),
            tx_hash: w
                .transaction_hash
                .ok_or_else(|| missing("hash de transaction"))?
                .to_ascii_lowercase(),
            log_index: parse_quantity(&w.log_index.ok_or_else(|| missing("index"))?)?,
            removed: w.removed,
        })
    }
}

impl Chain for JsonRpc {
    async fn block_number(&self) -> Result<u64> {
        let value = self.request("eth_blockNumber", json!([])).await?;
        parse_quantity(value.as_str().context("eth_blockNumber : texte attendu")?)
    }

    async fn block_hash(&self, number: u64) -> Result<Option<String>> {
        let value = self
            .request(
                "eth_getBlockByNumber",
                json!([format!("0x{number:x}"), false]),
            )
            .await?;
        if value.is_null() {
            return Ok(None);
        }
        let block: WireBlock = serde_json::from_value(value)?;
        Ok(block.hash.map(|h| h.to_ascii_lowercase()))
    }

    async fn logs(&self, filter: &LogFilter) -> Result<Vec<RawLog>> {
        let params = json!([{
            "address": filter.address,
            "fromBlock": format!("0x{:x}", filter.from_block),
            "toBlock": format!("0x{:x}", filter.to_block),
            "topics": [filter.topics0],
        }]);
        let value = self.request("eth_getLogs", params).await?;
        let wire: Vec<WireLog> = serde_json::from_value(value)?;
        wire.into_iter().map(RawLog::try_from).collect()
    }

    async fn call(&self, to: &str, data: &str) -> Result<Vec<u8>> {
        let value = self
            .request(
                "eth_call",
                json!([{ "to": to, "data": format!("0x{data}") }, "latest"]),
            )
            .await?;
        decode_hex(value.as_str().context("eth_call : texte attendu")?)
    }
}
