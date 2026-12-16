//! Indexeur : lit les événements du coffre bloc par bloc, n'indexe que les blocs confirmés,
//! reprend là où il s'était arrêté et revient en arrière si la chaîne s'est réorganisée.

use anyhow::{bail, Context, Result};
use primitive_types::U256;
use sqlx::SqlitePool;
use tracing::{info, warn};

use crate::abi::{self, data_words, decode_u256, encode_u256, word_to_address};
use crate::chain::{Chain, LogFilter, RawLog};
use crate::db::{self, Checkpoint, EventRow, TransferRow, VaultState};

#[derive(Debug, Clone)]
pub struct IndexerConfig {
    pub vault: String,
    pub start_block: u64,
    /// Nombre de blocs à attendre avant de considérer un bloc comme acquis.
    pub confirmations: u64,
    /// Profondeur du retour arrière quand une réorganisation est détectée.
    pub rewind_depth: u64,
    /// Nombre maximal de blocs lus par requête `eth_getLogs`.
    pub batch_blocks: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tick {
    /// Blocs `from..=to` indexés, avec le nombre d'événements du coffre trouvés.
    Indexed { from: u64, to: u64, events: usize },
    /// Rien de nouveau de confirmé.
    UpToDate { safe_head: u64 },
    /// Réorganisation détectée : retour au bloc indiqué.
    Rewound { to: u64 },
}

pub struct Topics {
    pub deposit: String,
    pub withdraw: String,
    pub yield_: String,
    pub transfer: String,
}

impl Topics {
    pub fn new() -> Self {
        Self {
            deposit: abi::topic(abi::SIG_DEPOSIT),
            withdraw: abi::topic(abi::SIG_WITHDRAW),
            yield_: abi::topic(abi::SIG_YIELD),
            transfer: abi::topic(abi::SIG_TRANSFER),
        }
    }

    fn all(&self) -> Vec<String> {
        vec![
            self.deposit.clone(),
            self.withdraw.clone(),
            self.yield_.clone(),
            self.transfer.clone(),
        ]
    }
}

impl Default for Topics {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decoded {
    Event(EventRow),
    Transfer(TransferRow),
}

/// Traduit un journal brut en ligne à stocker. Un journal inconnu renvoie `None`.
pub fn decode(log: &RawLog, topics: &Topics) -> Result<Option<Decoded>> {
    let Some(topic0) = log.topics.first() else {
        return Ok(None);
    };
    let topic_at = |i: usize| -> Result<String> {
        let t = log
            .topics
            .get(i)
            .with_context(|| format!("sujet {i} manquant"))?;
        word_to_address(t)
    };
    let words = data_words(&log.data)?;
    let word = |i: usize| -> Result<U256> {
        words
            .get(i)
            .copied()
            .with_context(|| format!("mot {i} manquant"))
    };
    let base = |kind: &str,
                account: String,
                counterparty: Option<String>,
                assets: U256,
                shares: Option<U256>| {
        EventRow {
            tx_hash: log.tx_hash.clone(),
            log_index: log.log_index,
            block_number: log.block_number,
            kind: kind.to_string(),
            account,
            counterparty,
            assets: assets.to_string(),
            shares: shares.map(|s| s.to_string()),
        }
    };

    let decoded = if *topic0 == topics.deposit {
        // Deposit(sender indexé, owner indexé, assets, shares)
        Decoded::Event(base(
            "depot",
            topic_at(2)?,
            Some(topic_at(1)?),
            word(0)?,
            Some(word(1)?),
        ))
    } else if *topic0 == topics.withdraw {
        // Withdraw(sender indexé, receiver indexé, owner indexé, assets, shares)
        Decoded::Event(base(
            "retrait",
            topic_at(3)?,
            Some(topic_at(2)?),
            word(0)?,
            Some(word(1)?),
        ))
    } else if *topic0 == topics.yield_ {
        // YieldDistributed(from indexé, amount, totalAssetsAfter)
        Decoded::Event(base("rendement", topic_at(1)?, None, word(0)?, None))
    } else if *topic0 == topics.transfer {
        Decoded::Transfer(TransferRow {
            tx_hash: log.tx_hash.clone(),
            log_index: log.log_index,
            block_number: log.block_number,
            from_addr: topic_at(1)?,
            to_addr: topic_at(2)?,
            value: word(0)?.to_string(),
        })
    } else {
        return Ok(None);
    };
    Ok(Some(decoded))
}

pub struct Indexer<C> {
    chain: C,
    pool: SqlitePool,
    cfg: IndexerConfig,
    topics: Topics,
}

impl<C: Chain> Indexer<C> {
    pub fn new(chain: C, pool: SqlitePool, cfg: IndexerConfig) -> Self {
        Self {
            chain,
            pool,
            cfg,
            topics: Topics::new(),
        }
    }

    pub fn chain(&self) -> &C {
        &self.chain
    }

    /// Un passage : vérifie le dernier bloc indexé, puis indexe au plus `batch_blocks` blocs confirmés.
    pub async fn tick(&self) -> Result<Tick> {
        let head = self.chain.block_number().await?;
        let safe_head = head.saturating_sub(self.cfg.confirmations);

        let checkpoint = db::checkpoint(&self.pool).await?;
        if let Some(cp) = &checkpoint {
            let current = self.chain.block_hash(cp.block_number).await?;
            if current.as_deref() != Some(cp.block_hash.as_str()) {
                return self.rewind(cp.block_number).await;
            }
        }

        let from = checkpoint.map_or(self.cfg.start_block, |cp| cp.block_number + 1);
        if from > safe_head {
            return Ok(Tick::UpToDate { safe_head });
        }
        let to = safe_head.min(from + self.cfg.batch_blocks.max(1) - 1);

        let filter = LogFilter {
            address: self.cfg.vault.clone(),
            topics0: self.topics.all(),
            from_block: from,
            to_block: to,
        };
        let logs = self.chain.logs(&filter).await?;
        let Some(to_hash) = self.chain.block_hash(to).await? else {
            bail!("bloc {to} introuvable alors qu'il est confirmé");
        };

        let mut tx = self.pool.begin().await?;
        let mut events = 0;
        for log in logs
            .iter()
            .filter(|l| !l.removed && l.address == self.cfg.vault)
        {
            match decode(log, &self.topics)? {
                Some(Decoded::Event(e)) => {
                    db::insert_event(&mut tx, &e, &log.block_hash).await?;
                    events += 1;
                }
                Some(Decoded::Transfer(t)) => db::insert_transfer(&mut tx, &t).await?,
                None => {}
            }
        }
        db::set_checkpoint(
            &mut tx,
            &Checkpoint {
                block_number: to,
                block_hash: to_hash,
            },
        )
        .await?;
        tx.commit().await?;

        Ok(Tick::Indexed { from, to, events })
    }

    async fn rewind(&self, reorged_at: u64) -> Result<Tick> {
        let target = reorged_at.saturating_sub(self.cfg.rewind_depth);
        warn!(
            bloc = reorged_at,
            retour = target,
            "réorganisation détectée"
        );
        let mut tx = self.pool.begin().await?;
        db::delete_after(&mut tx, target).await?;
        if target < self.cfg.start_block {
            db::clear_checkpoint(&mut tx).await?;
            db::delete_after(&mut tx, 0).await?;
        } else {
            let hash =
                self.chain.block_hash(target).await?.with_context(|| {
                    format!("bloc {target} introuvable pendant le retour arrière")
                })?;
            db::set_checkpoint(
                &mut tx,
                &Checkpoint {
                    block_number: target,
                    block_hash: hash,
                },
            )
            .await?;
        }
        tx.commit().await?;
        Ok(Tick::Rewound { to: target })
    }

    /// Lit l'état courant du coffre sur la chaîne et le garde en base pour l'API.
    pub async fn refresh_state(&self) -> Result<VaultState> {
        let vault = &self.cfg.vault;
        let read = |sig: &'static str, arg: Option<U256>| async move {
            let mut data = abi::selector(sig);
            if let Some(a) = arg {
                data.push_str(&encode_u256(a));
            }
            let bytes = self.chain.call(vault, &data).await?;
            decode_u256(&bytes)
        };
        let share_decimals = read("decimals()", None).await?.low_u32();
        let asset_raw = self.chain.call(vault, &abi::selector("asset()")).await?;
        let asset = word_to_address(&format!(
            "0x{}",
            hex::encode(asset_raw.get(..32).unwrap_or_default())
        ))?;
        let asset_decimals = decode_u256(
            &self
                .chain
                .call(&asset, &abi::selector("decimals()"))
                .await?,
        )?
        .low_u32();
        let total_assets = read("totalAssets()", None).await?;
        let total_supply = read("totalSupply()", None).await?;
        let block_number = self.chain.block_number().await?;

        let state = VaultState {
            block_number,
            asset_decimals,
            share_decimals,
            total_assets: total_assets.to_string(),
            total_supply: total_supply.to_string(),
        };
        db::save_vault_state(&self.pool, &state).await?;
        Ok(state)
    }

    /// Boucle sans fin : indexe tant qu'il y a du retard, puis attend `poll`.
    pub async fn run(&self, poll: std::time::Duration) {
        loop {
            match self.tick().await {
                Ok(Tick::Indexed { from, to, events }) => {
                    info!(from, to, events, "blocs indexés");
                    continue;
                }
                Ok(Tick::Rewound { to }) => {
                    info!(to, "reprise après réorganisation");
                    continue;
                }
                Ok(Tick::UpToDate { .. }) => {}
                Err(err) => {
                    warn!(erreur = %err, "passage d'indexation en échec, nouvel essai plus tard")
                }
            }
            if let Err(err) = self.refresh_state().await {
                warn!(erreur = %err, "lecture de l'état du coffre en échec");
            }
            tokio::time::sleep(poll).await;
        }
    }
}
