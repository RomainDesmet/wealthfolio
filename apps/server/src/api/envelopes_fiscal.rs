//! « Fiscalité et frais »: the latent tax and fees of every account, the
//! tab's settings, and the funds' ongoing charges entered on the asset page.

use std::sync::Arc;

use crate::{error::ApiResult, main_lib::AppState};
use axum::{
    extract::{Path, Query},
    routing::{get, post, put},
    Json, Router,
};
use rust_decimal::Decimal;
use serde::Deserialize;
use wealthfolio_core::envelopes::{
    AssetOngoingCharges, FiscalOverview, FiscalSettings, ProviderChargesRead,
};

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FiscalQuery {
    /// Overrides the stored return assumption for this read.
    #[serde(default)]
    assumed_return_pct: Option<Decimal>,
}

async fn get_fiscal_overview(
    Query(query): Query<FiscalQuery>,
    axum::Extension(state): axum::Extension<Arc<AppState>>,
) -> ApiResult<Json<FiscalOverview>> {
    Ok(Json(
        state
            .envelope_service
            .get_fiscal_overview(query.assumed_return_pct)
            .await?,
    ))
}

async fn save_fiscal_settings(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
    Json(settings): Json<FiscalSettings>,
) -> ApiResult<Json<FiscalSettings>> {
    Ok(Json(
        state
            .envelope_service
            .save_fiscal_settings(settings)
            .await?,
    ))
}

async fn get_ongoing_charges(
    Path(asset_id): Path<String>,
    axum::Extension(state): axum::Extension<Arc<AppState>>,
) -> ApiResult<Json<AssetOngoingCharges>> {
    Ok(Json(
        state
            .envelope_service
            .get_asset_ongoing_charges(&asset_id)?,
    ))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct OngoingChargesBody {
    /// Percent per year; null goes back to the provider's figure.
    ongoing_charges_pct: Option<Decimal>,
}

async fn save_ongoing_charges(
    Path(asset_id): Path<String>,
    axum::Extension(state): axum::Extension<Arc<AppState>>,
    Json(body): Json<OngoingChargesBody>,
) -> ApiResult<Json<AssetOngoingCharges>> {
    Ok(Json(
        state
            .envelope_service
            .save_asset_ongoing_charges(&asset_id, body.ongoing_charges_pct)
            .await?,
    ))
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProviderChargesBody {
    /// The funds to ask about; none asks about every fund held.
    #[serde(default)]
    asset_ids: Option<Vec<String>>,
}

async fn read_provider_ongoing_charges(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
    Json(body): Json<ProviderChargesBody>,
) -> ApiResult<Json<ProviderChargesRead>> {
    Ok(Json(
        state
            .envelope_service
            .read_provider_ongoing_charges(body.asset_ids)
            .await?,
    ))
}

pub fn router<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/envelopes/fiscal", get(get_fiscal_overview))
        .route("/envelopes/fiscal/settings", put(save_fiscal_settings))
        .route(
            "/envelopes/ongoing-charges/{asset_id}",
            get(get_ongoing_charges).put(save_ongoing_charges),
        )
        .route(
            "/envelopes/provider-ongoing-charges",
            post(read_provider_ongoing_charges),
        )
}
