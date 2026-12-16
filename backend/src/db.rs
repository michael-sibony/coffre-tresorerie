//! Stockage SQLite : point de reprise, événements du coffre, mouvements de parts, état du coffre.

use std::str::FromStr;

use anyhow::Result;
use serde::Serialize;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, Sqlite, SqlitePool, Transaction};

const SCHEMA: &[&str] = &[
    "CREATE TABLE IF NOT EXISTS checkpoint (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        block_number INTEGER NOT NULL,
        block_hash TEXT NOT NULL
    )",
    "CREATE TABLE IF NOT EXISTS events (
        tx_hash TEXT NOT NULL,
        log_index INTEGER NOT NULL,
        block_number INTEGER NOT NULL,
        block_hash TEXT NOT NULL,
        kind TEXT NOT NULL,
        account TEXT NOT NULL,
        counterparty TEXT,
        assets TEXT NOT NULL,
        shares TEXT,
        PRIMARY KEY (tx_hash, log_index)
    )",
    "CREATE INDEX IF NOT EXISTS events_by_block ON events (block_number DESC, log_index DESC)",
    "CREATE INDEX IF NOT EXISTS events_by_account ON events (account)",
    "CREATE TABLE IF NOT EXISTS share_transfers (
        tx_hash TEXT NOT NULL,
        log_index INTEGER NOT NULL,
        block_number INTEGER NOT NULL,
        from_addr TEXT NOT NULL,
        to_addr TEXT NOT NULL,
        value TEXT NOT NULL,
        PRIMARY KEY (tx_hash, log_index)
    )",
    "CREATE INDEX IF NOT EXISTS transfers_from ON share_transfers (from_addr)",
    "CREATE INDEX IF NOT EXISTS transfers_to ON share_transfers (to_addr)",
    "CREATE TABLE IF NOT EXISTS vault_state (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        block_number INTEGER NOT NULL,
        asset_decimals INTEGER NOT NULL,
        share_decimals INTEGER NOT NULL,
        total_assets TEXT NOT NULL,
        total_supply TEXT NOT NULL
    )",
];

pub async fn connect(url: &str) -> Result<SqlitePool> {
    let options = SqliteConnectOptions::from_str(url)?.create_if_missing(true);
    // Une seule connexion en mémoire, sinon chaque connexion verrait sa propre base vide.
    let max = if url.contains(":memory:") { 1 } else { 4 };
    let pool = SqlitePoolOptions::new()
        .max_connections(max)
        .connect_with(options)
        .await?;
    migrate(&pool).await?;
    Ok(pool)
}

pub async fn migrate(pool: &SqlitePool) -> Result<()> {
    for statement in SCHEMA {
        sqlx::query(statement).execute(pool).await?;
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checkpoint {
    pub block_number: u64,
    pub block_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EventRow {
    pub tx_hash: String,
    pub log_index: u64,
    pub block_number: u64,
    pub kind: String,
    pub account: String,
    pub counterparty: Option<String>,
    pub assets: String,
    pub shares: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferRow {
    pub tx_hash: String,
    pub log_index: u64,
    pub block_number: u64,
    pub from_addr: String,
    pub to_addr: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VaultState {
    pub block_number: u64,
    pub asset_decimals: u32,
    pub share_decimals: u32,
    pub total_assets: String,
    pub total_supply: String,
}

fn to_i64(v: u64) -> i64 {
    i64::try_from(v).unwrap_or(i64::MAX)
}

fn to_u64(v: i64) -> u64 {
    u64::try_from(v).unwrap_or(0)
}

pub async fn checkpoint(pool: &SqlitePool) -> Result<Option<Checkpoint>> {
    let row = sqlx::query("SELECT block_number, block_hash FROM checkpoint WHERE id = 1")
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|r| Checkpoint {
        block_number: to_u64(r.get("block_number")),
        block_hash: r.get("block_hash"),
    }))
}

pub async fn set_checkpoint(tx: &mut Transaction<'_, Sqlite>, cp: &Checkpoint) -> Result<()> {
    sqlx::query(
        "INSERT INTO checkpoint (id, block_number, block_hash) VALUES (1, ?, ?)
         ON CONFLICT (id) DO UPDATE SET block_number = excluded.block_number, block_hash = excluded.block_hash",
    )
    .bind(to_i64(cp.block_number))
    .bind(&cp.block_hash)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn clear_checkpoint(tx: &mut Transaction<'_, Sqlite>) -> Result<()> {
    sqlx::query("DELETE FROM checkpoint")
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Insertion idempotente : rejouer le même bloc ne crée pas de doublon.
pub async fn insert_event(
    tx: &mut Transaction<'_, Sqlite>,
    e: &EventRow,
    block_hash: &str,
) -> Result<()> {
    sqlx::query(
        "INSERT OR IGNORE INTO events
         (tx_hash, log_index, block_number, block_hash, kind, account, counterparty, assets, shares)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&e.tx_hash)
    .bind(to_i64(e.log_index))
    .bind(to_i64(e.block_number))
    .bind(block_hash)
    .bind(&e.kind)
    .bind(&e.account)
    .bind(&e.counterparty)
    .bind(&e.assets)
    .bind(&e.shares)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn insert_transfer(tx: &mut Transaction<'_, Sqlite>, t: &TransferRow) -> Result<()> {
    sqlx::query(
        "INSERT OR IGNORE INTO share_transfers (tx_hash, log_index, block_number, from_addr, to_addr, value)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(&t.tx_hash)
    .bind(to_i64(t.log_index))
    .bind(to_i64(t.block_number))
    .bind(&t.from_addr)
    .bind(&t.to_addr)
    .bind(&t.value)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Efface tout ce qui a été indexé après `block_number` (retour arrière après réorganisation).
pub async fn delete_after(tx: &mut Transaction<'_, Sqlite>, block_number: u64) -> Result<()> {
    let n = to_i64(block_number);
    sqlx::query("DELETE FROM events WHERE block_number > ?")
        .bind(n)
        .execute(&mut **tx)
        .await?;
    sqlx::query("DELETE FROM share_transfers WHERE block_number > ?")
        .bind(n)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub async fn save_vault_state(pool: &SqlitePool, s: &VaultState) -> Result<()> {
    sqlx::query(
        "INSERT INTO vault_state (id, block_number, asset_decimals, share_decimals, total_assets, total_supply)
         VALUES (1, ?, ?, ?, ?, ?)
         ON CONFLICT (id) DO UPDATE SET block_number = excluded.block_number,
           asset_decimals = excluded.asset_decimals, share_decimals = excluded.share_decimals,
           total_assets = excluded.total_assets, total_supply = excluded.total_supply",
    )
    .bind(to_i64(s.block_number))
    .bind(i64::from(s.asset_decimals))
    .bind(i64::from(s.share_decimals))
    .bind(&s.total_assets)
    .bind(&s.total_supply)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn vault_state(pool: &SqlitePool) -> Result<Option<VaultState>> {
    let row = sqlx::query(
        "SELECT block_number, asset_decimals, share_decimals, total_assets, total_supply FROM vault_state WHERE id = 1",
    )
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|r| VaultState {
        block_number: to_u64(r.get("block_number")),
        asset_decimals: u32::try_from(r.get::<i64, _>("asset_decimals")).unwrap_or(0),
        share_decimals: u32::try_from(r.get::<i64, _>("share_decimals")).unwrap_or(0),
        total_assets: r.get("total_assets"),
        total_supply: r.get("total_supply"),
    }))
}

fn event_from_row(r: &sqlx::sqlite::SqliteRow) -> EventRow {
    EventRow {
        tx_hash: r.get("tx_hash"),
        log_index: to_u64(r.get("log_index")),
        block_number: to_u64(r.get("block_number")),
        kind: r.get("kind"),
        account: r.get("account"),
        counterparty: r.get("counterparty"),
        assets: r.get("assets"),
        shares: r.get("shares"),
    }
}

const EVENT_COLUMNS: &str =
    "tx_hash, log_index, block_number, kind, account, counterparty, assets, shares";

pub async fn latest_events(pool: &SqlitePool, limit: u32) -> Result<Vec<EventRow>> {
    let sql = format!(
        "SELECT {EVENT_COLUMNS} FROM events ORDER BY block_number DESC, log_index DESC LIMIT ?"
    );
    let rows = sqlx::query(&sql)
        .bind(i64::from(limit))
        .fetch_all(pool)
        .await?;
    Ok(rows.iter().map(event_from_row).collect())
}

pub async fn events_for(pool: &SqlitePool, account: &str, limit: u32) -> Result<Vec<EventRow>> {
    let sql = format!(
        "SELECT {EVENT_COLUMNS} FROM events WHERE account = ? ORDER BY block_number DESC, log_index DESC LIMIT ?"
    );
    let rows = sqlx::query(&sql)
        .bind(account)
        .bind(i64::from(limit))
        .fetch_all(pool)
        .await?;
    Ok(rows.iter().map(event_from_row).collect())
}

/// Montants (en texte décimal) des parts reçues et envoyées par une adresse.
pub async fn transfer_values(
    pool: &SqlitePool,
    account: &str,
) -> Result<(Vec<String>, Vec<String>)> {
    let incoming = sqlx::query("SELECT value FROM share_transfers WHERE to_addr = ?")
        .bind(account)
        .fetch_all(pool)
        .await?
        .iter()
        .map(|r| r.get::<String, _>("value"))
        .collect();
    let outgoing = sqlx::query("SELECT value FROM share_transfers WHERE from_addr = ?")
        .bind(account)
        .fetch_all(pool)
        .await?
        .iter()
        .map(|r| r.get::<String, _>("value"))
        .collect();
    Ok((incoming, outgoing))
}

pub async fn counts(pool: &SqlitePool) -> Result<(u64, u64)> {
    let row = sqlx::query(
        "SELECT (SELECT COUNT(*) FROM events) AS n_events,
                (SELECT COUNT(DISTINCT account) FROM events WHERE kind = 'depot') AS n_depositors",
    )
    .fetch_one(pool)
    .await?;
    Ok((to_u64(row.get("n_events")), to_u64(row.get("n_depositors"))))
}
