//! Parcours complets de l'indexeur et de l'API sur une chaîne simulée en mémoire.

use std::sync::{Arc, Mutex};

use anyhow::{anyhow, Result};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use primitive_types::U256;
use serde_json::Value;
use tower::ServiceExt;

use coffre_indexeur::abi::{self, encode_u256};
use coffre_indexeur::api::{self, AppState};
use coffre_indexeur::chain::{Chain, LogFilter, RawLog};
use coffre_indexeur::db;
use coffre_indexeur::indexer::{Indexer, IndexerConfig, Tick};

const VAULT: &str = "0x00000000000000000000000000000000000000aa";
const ASSET: &str = "0x00000000000000000000000000000000000000bb";
const ALICE: &str = "0x000000000000000000000000000000000000a11c";
const ZERO: &str = "0x0000000000000000000000000000000000000000";

#[derive(Default)]
struct State {
    head: u64,
    /// Suffixe de fourche : changer sa valeur à partir d'un bloc simule une réorganisation.
    fork_from: Option<(u64, &'static str)>,
    logs: Vec<RawLog>,
}

#[derive(Clone, Default)]
struct FakeChain(Arc<Mutex<State>>);

impl FakeChain {
    fn hash_of(state: &State, n: u64) -> String {
        match state.fork_from {
            Some((from, tag)) if n >= from => format!("0x{n:x}-{tag}"),
            _ => format!("0x{n:x}"),
        }
    }

    fn set_head(&self, head: u64) {
        self.0.lock().unwrap().head = head;
    }

    fn push(&self, log: RawLog) {
        self.0.lock().unwrap().logs.push(log);
    }

    /// Remplace les blocs à partir de `from` par une autre branche et ses journaux.
    fn reorg(&self, from: u64, tag: &'static str, logs: Vec<RawLog>) {
        let mut s = self.0.lock().unwrap();
        s.fork_from = Some((from, tag));
        s.logs.retain(|l| l.block_number < from);
        s.logs.extend(logs);
    }

    fn log_hash(&self, n: u64) -> String {
        Self::hash_of(&self.0.lock().unwrap(), n)
    }
}

impl Chain for FakeChain {
    async fn block_number(&self) -> Result<u64> {
        Ok(self.0.lock().unwrap().head)
    }

    async fn block_hash(&self, number: u64) -> Result<Option<String>> {
        let s = self.0.lock().unwrap();
        Ok((number <= s.head).then(|| Self::hash_of(&s, number)))
    }

    async fn logs(&self, f: &LogFilter) -> Result<Vec<RawLog>> {
        let s = self.0.lock().unwrap();
        Ok(s.logs
            .iter()
            .filter(|l| l.address == f.address)
            .filter(|l| l.block_number >= f.from_block && l.block_number <= f.to_block)
            .filter(|l| f.topics0.contains(&l.topics[0]))
            .cloned()
            .collect())
    }

    async fn call(&self, to: &str, data: &str) -> Result<Vec<u8>> {
        let sel = &data[..8];
        let word = |v: u64| abi::decode_hex(&encode_u256(U256::from(v)));
        if sel == abi::selector("decimals()") {
            return word(if to == VAULT { 12 } else { 6 });
        }
        if sel == abi::selector("asset()") {
            return abi::decode_hex(&format!("{:0>64}", &ASSET[2..]));
        }
        if sel == abi::selector("totalAssets()") {
            return word(25_020_000_000);
        }
        if sel == abi::selector("totalSupply()") {
            return word(25_000_000_000_000_000);
        }
        Err(anyhow!("appel inattendu {to} {data}"))
    }
}

fn pad(addr: &str) -> String {
    format!("0x{:0>64}", &addr[2..])
}

fn deposit_log(
    chain: &FakeChain,
    block: u64,
    tx: &str,
    owner: &str,
    assets: u64,
    shares: u64,
) -> RawLog {
    RawLog {
        address: VAULT.into(),
        topics: vec![abi::topic(abi::SIG_DEPOSIT), pad(owner), pad(owner)],
        data: format!(
            "0x{}{}",
            encode_u256(U256::from(assets)),
            encode_u256(U256::from(shares))
        ),
        block_number: block,
        block_hash: chain.log_hash(block),
        tx_hash: tx.into(),
        log_index: 0,
        removed: false,
    }
}

fn mint_log(chain: &FakeChain, block: u64, tx: &str, to: &str, shares: u64) -> RawLog {
    RawLog {
        address: VAULT.into(),
        topics: vec![abi::topic(abi::SIG_TRANSFER), pad(ZERO), pad(to)],
        data: format!("0x{}", encode_u256(U256::from(shares))),
        block_number: block,
        block_hash: chain.log_hash(block),
        tx_hash: tx.into(),
        log_index: 1,
        removed: false,
    }
}

fn config(rewind_depth: u64) -> IndexerConfig {
    IndexerConfig {
        vault: VAULT.into(),
        start_block: 10,
        confirmations: 6,
        rewind_depth,
        batch_blocks: 100,
    }
}

async fn setup(rewind_depth: u64) -> (FakeChain, Indexer<FakeChain>, sqlx::SqlitePool) {
    let chain = FakeChain::default();
    let pool = db::connect("sqlite::memory:").await.unwrap();
    let indexer = Indexer::new(chain.clone(), pool.clone(), config(rewind_depth));
    (chain, indexer, pool)
}

#[tokio::test]
async fn indexe_seulement_les_blocs_confirmes() {
    let (chain, indexer, pool) = setup(4).await;
    chain.set_head(20);
    chain.push(deposit_log(
        &chain,
        12,
        "0xt1",
        ALICE,
        1_000_000_000,
        1_000_000_000_000_000,
    ));
    chain.push(deposit_log(
        &chain,
        16,
        "0xt2",
        ALICE,
        2_000_000,
        2_000_000_000_000,
    ));

    let tick = indexer.tick().await.unwrap();
    assert_eq!(
        tick,
        Tick::Indexed {
            from: 10,
            to: 14,
            events: 1
        }
    );
    assert_eq!(
        indexer.tick().await.unwrap(),
        Tick::UpToDate { safe_head: 14 }
    );

    chain.set_head(30);
    let tick = indexer.tick().await.unwrap();
    assert_eq!(
        tick,
        Tick::Indexed {
            from: 15,
            to: 24,
            events: 1
        }
    );
    assert_eq!(db::latest_events(&pool, 10).await.unwrap().len(), 2);
}

#[tokio::test]
async fn revient_en_arriere_apres_une_reorganisation() {
    let (chain, indexer, pool) = setup(4).await;
    chain.set_head(20);
    chain.push(deposit_log(
        &chain,
        12,
        "0xancien",
        ALICE,
        1_000_000,
        1_000_000_000_000,
    ));
    indexer.tick().await.unwrap();
    assert_eq!(
        db::latest_events(&pool, 10).await.unwrap()[0].tx_hash,
        "0xancien"
    );

    // La branche change à partir du bloc 11 : l'ancien dépôt disparaît, un autre le remplace.
    chain.reorg(11, "b", vec![]);
    chain.push(deposit_log(
        &chain,
        13,
        "0xnouveau",
        ALICE,
        3_000_000,
        3_000_000_000_000,
    ));

    assert_eq!(indexer.tick().await.unwrap(), Tick::Rewound { to: 10 });
    assert!(db::latest_events(&pool, 10).await.unwrap().is_empty());

    assert_eq!(
        indexer.tick().await.unwrap(),
        Tick::Indexed {
            from: 11,
            to: 14,
            events: 1
        }
    );
    let events = db::latest_events(&pool, 10).await.unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].tx_hash, "0xnouveau");
}

#[tokio::test]
async fn reorganisation_plus_profonde_que_le_debut_repart_de_zero() {
    let (chain, indexer, pool) = setup(64).await;
    chain.set_head(20);
    chain.push(deposit_log(
        &chain,
        12,
        "0xt1",
        ALICE,
        1_000_000,
        1_000_000_000_000,
    ));
    indexer.tick().await.unwrap();

    chain.reorg(10, "c", vec![]);
    assert_eq!(indexer.tick().await.unwrap(), Tick::Rewound { to: 0 });
    assert!(db::checkpoint(&pool).await.unwrap().is_none());
    assert_eq!(
        indexer.tick().await.unwrap(),
        Tick::Indexed {
            from: 10,
            to: 14,
            events: 0
        }
    );
}

#[tokio::test]
async fn rejouer_les_memes_blocs_ne_cree_pas_de_doublon() {
    let (chain, indexer, pool) = setup(4).await;
    chain.set_head(20);
    chain.push(deposit_log(
        &chain,
        12,
        "0xt1",
        ALICE,
        1_000_000,
        1_000_000_000_000,
    ));
    indexer.tick().await.unwrap();

    // Même branche, mais le point de reprise est forcé en arrière : les blocs 11 à 14 sont relus.
    let mut tx = pool.begin().await.unwrap();
    db::set_checkpoint(
        &mut tx,
        &db::Checkpoint {
            block_number: 10,
            block_hash: chain.log_hash(10),
        },
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();

    indexer.tick().await.unwrap();
    assert_eq!(db::latest_events(&pool, 10).await.unwrap().len(), 1);
}

async fn get(app: axum::Router, uri: &str) -> (StatusCode, Value) {
    let response = app
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
async fn api_de_bout_en_bout() {
    let (chain, indexer, pool) = setup(4).await;
    chain.set_head(20);
    chain.push(deposit_log(
        &chain,
        12,
        "0xt1",
        ALICE,
        25_000_000_000,
        25_000_000_000_000_000,
    ));
    chain.push(mint_log(&chain, 12, "0xt1", ALICE, 25_000_000_000_000_000));
    indexer.tick().await.unwrap();
    let app = api::router(AppState {
        pool: pool.clone(),
        vault: VAULT.into(),
        chain_id: 11_155_111,
    });

    let (status, _) = get(app.clone(), "/vault").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);

    indexer.refresh_state().await.unwrap();

    let (status, health) = get(app.clone(), "/health").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(health["dernier_bloc_indexe"], 14);

    let (_, vault) = get(app.clone(), "/vault").await;
    assert_eq!(vault["encours"], "25020.000000");
    assert_eq!(vault["prix_de_la_part"], "1.000799");
    assert_eq!(vault["nombre_deposants"], 1);

    let (_, events) = get(app.clone(), "/events?limit=5").await;
    assert_eq!(events[0]["type_operation"], "depot");
    assert_eq!(events[0]["montant"], "25000.000000");

    let (status, pos) = get(
        app.clone(),
        &format!("/positions/{}", ALICE.to_uppercase().replace("0X", "0x")),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(pos["parts"], "25000.000000000000");
    assert_eq!(pos["valeur_estimee"], "25019.999999");
    assert_eq!(pos["operations"].as_array().unwrap().len(), 1);

    let (status, _) = get(app, "/positions/pas-une-adresse").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}
