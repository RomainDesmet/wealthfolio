use std::sync::Arc;

use crate::{error::ApiResult, main_lib::AppState};
use axum::{
    extract::Path,
    http::StatusCode,
    routing::{delete, get},
    Json, Router,
};
use chrono::NaiveDate;
use wealthfolio_core::envelopes::{
    AccountEnvelopeOverview, EnvelopeFacts, EnvelopeRule, EnvelopeRuleSet,
};

async fn get_envelopes(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
) -> ApiResult<Json<Vec<AccountEnvelopeOverview>>> {
    Ok(Json(state.envelope_service.get_overviews()?))
}

async fn get_account_envelope(
    Path(account_id): Path<String>,
    axum::Extension(state): axum::Extension<Arc<AppState>>,
) -> ApiResult<Json<AccountEnvelopeOverview>> {
    Ok(Json(
        state.envelope_service.get_account_overview(&account_id)?,
    ))
}

async fn save_account_envelope(
    Path(account_id): Path<String>,
    axum::Extension(state): axum::Extension<Arc<AppState>>,
    Json(facts): Json<EnvelopeFacts>,
) -> ApiResult<Json<AccountEnvelopeOverview>> {
    Ok(Json(
        state
            .envelope_service
            .save_envelope(&account_id, facts)
            .await?,
    ))
}

async fn delete_account_envelope(
    Path(account_id): Path<String>,
    axum::Extension(state): axum::Extension<Arc<AppState>>,
) -> ApiResult<StatusCode> {
    state.envelope_service.delete_envelope(&account_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn get_envelope_rules(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
) -> ApiResult<Json<Vec<EnvelopeRule>>> {
    Ok(Json(state.envelope_service.get_rules()?))
}

async fn save_envelope_rule_set(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
    Json(set): Json<EnvelopeRuleSet>,
) -> ApiResult<Json<Vec<EnvelopeRule>>> {
    Ok(Json(state.envelope_service.save_rule_set(set).await?))
}

async fn delete_envelope_rule_set(
    Path(effective_from): Path<NaiveDate>,
    axum::Extension(state): axum::Extension<Arc<AppState>>,
) -> ApiResult<Json<Vec<EnvelopeRule>>> {
    Ok(Json(
        state
            .envelope_service
            .delete_rule_set(effective_from)
            .await?,
    ))
}

pub fn router<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/envelopes", get(get_envelopes))
        .route(
            "/envelopes/accounts/{account_id}",
            get(get_account_envelope)
                .put(save_account_envelope)
                .delete(delete_account_envelope),
        )
        .route(
            "/envelopes/rules",
            get(get_envelope_rules).put(save_envelope_rule_set),
        )
        .route(
            "/envelopes/rules/{effective_from}",
            delete(delete_envelope_rule_set),
        )
}
