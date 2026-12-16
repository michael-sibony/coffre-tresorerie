//! API REST en lecture seule, servie depuis la base de l'indexeur.

use axum::extract::{Path, Query, State};
use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use primitive_types::U256;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::SqlitePool;
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;

use crate::abi::{format_units, normalize_address, pow10};
use crate::db::{self, EventRow, VaultState};

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub vault: String,
    pub chain_id: u64,
}

pub fn router(state: AppState) -> Router {
    let cors = CorsLayer::new()
        .allow_methods([Method::GET])
        .allow_origin(Any);
    Router::new()
        .route("/health", get(health))
        .route("/vault", get(vault))
        .route("/events", get(events))
        .route("/positions/{address}", get(position))
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

pub enum ApiError {
    BadRequest(String),
    NotReady(String),
    Internal(anyhow::Error),
}

impl From<anyhow::Error> for ApiError {
    fn from(err: anyhow::Error) -> Self {
        Self::Internal(err)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            Self::BadRequest(m) => (StatusCode::BAD_REQUEST, m),
            Self::NotReady(m) => (StatusCode::SERVICE_UNAVAILABLE, m),
            Self::Internal(err) => {
                tracing::error!(erreur = %err, "erreur interne");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "erreur interne".to_string(),
                )
            }
        };
        (status, Json(json!({ "erreur": message }))).into_response()
    }
}

type ApiResult<T> = Result<Json<T>, ApiError>;

#[derive(Serialize)]
struct Health {
    statut: &'static str,
    dernier_bloc_indexe: Option<u64>,
}

async fn health(State(s): State<AppState>) -> ApiResult<Health> {
    let cp = db::checkpoint(&s.pool).await?;
    Ok(Json(Health {
        statut: "ok",
        dernier_bloc_indexe: cp.map(|c| c.block_number),
    }))
}

/// Valeur en actifs d'un nombre de parts, avec la formule exacte d'OpenZeppelin (arrondi inférieur) :
/// parts x (encours + 1) / (parts émises + 10^décalage).
pub fn shares_to_assets(shares: U256, state: &VaultState) -> U256 {
    let total_assets = U256::from_dec_str(&state.total_assets).unwrap_or_default();
    let total_supply = U256::from_dec_str(&state.total_supply).unwrap_or_default();
    let offset = state.share_decimals.saturating_sub(state.asset_decimals);
    let denominator = total_supply + pow10(offset);
    shares * (total_assets + U256::one()) / denominator
}

#[derive(Serialize)]
struct VaultView {
    adresse: String,
    chain_id: u64,
    bloc_lu: u64,
    dernier_bloc_indexe: Option<u64>,
    decimales_actif: u32,
    decimales_part: u32,
    encours: String,
    parts_emises: String,
    prix_de_la_part: String,
    nombre_operations: u64,
    nombre_deposants: u64,
}

async fn vault(State(s): State<AppState>) -> ApiResult<VaultView> {
    let Some(state) = db::vault_state(&s.pool).await? else {
        return Err(ApiError::NotReady("état du coffre pas encore lu".into()));
    };
    let one_share = pow10(state.share_decimals);
    let price = shares_to_assets(one_share, &state);
    let total_assets = U256::from_dec_str(&state.total_assets).unwrap_or_default();
    let total_supply = U256::from_dec_str(&state.total_supply).unwrap_or_default();
    let (nombre_operations, nombre_deposants) = db::counts(&s.pool).await?;
    let cp = db::checkpoint(&s.pool).await?;
    Ok(Json(VaultView {
        adresse: s.vault.clone(),
        chain_id: s.chain_id,
        bloc_lu: state.block_number,
        dernier_bloc_indexe: cp.map(|c| c.block_number),
        decimales_actif: state.asset_decimals,
        decimales_part: state.share_decimals,
        encours: format_units(total_assets, state.asset_decimals),
        parts_emises: format_units(total_supply, state.share_decimals),
        prix_de_la_part: format_units(price, state.asset_decimals),
        nombre_operations,
        nombre_deposants,
    }))
}

#[derive(Deserialize)]
struct EventsQuery {
    limit: Option<u32>,
}

#[derive(Serialize)]
struct EventView {
    type_operation: String,
    compte: String,
    contrepartie: Option<String>,
    montant: String,
    parts: Option<String>,
    bloc: u64,
    transaction: String,
}

fn view(e: EventRow, state: Option<&VaultState>) -> EventView {
    let (asset_dec, share_dec) = state.map_or((0, 0), |s| (s.asset_decimals, s.share_decimals));
    let fmt = |v: &str, dec: u32| {
        U256::from_dec_str(v).map_or_else(|_| v.to_string(), |n| format_units(n, dec))
    };
    EventView {
        montant: fmt(&e.assets, asset_dec),
        parts: e.shares.as_deref().map(|v| fmt(v, share_dec)),
        type_operation: e.kind,
        compte: e.account,
        contrepartie: e.counterparty,
        bloc: e.block_number,
        transaction: e.tx_hash,
    }
}

async fn events(
    State(s): State<AppState>,
    Query(q): Query<EventsQuery>,
) -> ApiResult<Vec<EventView>> {
    let limit = q.limit.unwrap_or(20).clamp(1, 200);
    let state = db::vault_state(&s.pool).await?;
    let rows = db::latest_events(&s.pool, limit).await?;
    Ok(Json(
        rows.into_iter().map(|e| view(e, state.as_ref())).collect(),
    ))
}

#[derive(Serialize)]
struct PositionView {
    adresse: String,
    parts: String,
    valeur_estimee: String,
    operations: Vec<EventView>,
}

fn sum(values: &[String]) -> U256 {
    values
        .iter()
        .filter_map(|v| U256::from_dec_str(v).ok())
        .fold(U256::zero(), |acc, v| acc.saturating_add(v))
}

async fn position(
    State(s): State<AppState>,
    Path(address): Path<String>,
) -> ApiResult<PositionView> {
    let address = normalize_address(&address).map_err(|e| ApiError::BadRequest(e.to_string()))?;
    let state = db::vault_state(&s.pool).await?;
    let (incoming, outgoing) = db::transfer_values(&s.pool, &address).await?;
    let shares = sum(&incoming).saturating_sub(sum(&outgoing));
    let (asset_dec, share_dec, value) = match &state {
        Some(st) => (
            st.asset_decimals,
            st.share_decimals,
            shares_to_assets(shares, st),
        ),
        None => (0, 0, U256::zero()),
    };
    let operations = db::events_for(&s.pool, &address, 50)
        .await?
        .into_iter()
        .map(|e| view(e, state.as_ref()))
        .collect();
    Ok(Json(PositionView {
        adresse: address,
        parts: format_units(shares, share_dec),
        valeur_estimee: format_units(value, asset_dec),
        operations,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valeur_des_parts_formule_openzeppelin() {
        // 25 000 tEUR déposés (6 décimales), décalage de 6 : 25 000 x 10^12 parts, puis 20 tEUR de rendement.
        let state = VaultState {
            block_number: 1,
            asset_decimals: 6,
            share_decimals: 12,
            total_assets: "25020000000".into(),
            total_supply: "25000000000000000".into(),
        };
        let price = shares_to_assets(pow10(12), &state);
        assert_eq!(format_units(price, 6), "1.000799");
    }
}
