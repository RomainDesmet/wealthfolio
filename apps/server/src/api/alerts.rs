//! Health Center alerts: computed on demand from the other screens' figures, kept a few
//! minutes, dismissed until their figure moves materially.

use std::sync::Arc;

use axum::{
    extract::Query,
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use wealthfolio_spending::alerts::{AlertSettings, AlertsReport};

use crate::{error::ApiResult, main_lib::AppState};

#[derive(Debug, Default, Deserialize)]
struct AlertsQuery {
    /// Compute again instead of reusing the alerts of the last minutes.
    #[serde(default)]
    refresh: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AlertIdBody {
    alert_id: String,
}

async fn get_alerts(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
    Query(query): Query<AlertsQuery>,
) -> ApiResult<Json<AlertsReport>> {
    let timezone = state.timezone()?;
    let base_currency = state.base_currency()?;
    Ok(Json(
        state
            .alerts_service
            .report(&timezone, &base_currency, query.refresh)
            .await?,
    ))
}

async fn dismiss_alert(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
    Json(body): Json<AlertIdBody>,
) -> ApiResult<Json<AlertsReport>> {
    let timezone = state.timezone()?;
    let base_currency = state.base_currency()?;
    Ok(Json(
        state
            .alerts_service
            .dismiss(&body.alert_id, &timezone, &base_currency)
            .await?,
    ))
}

async fn restore_alert(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
    Json(body): Json<AlertIdBody>,
) -> ApiResult<Json<AlertsReport>> {
    let timezone = state.timezone()?;
    let base_currency = state.base_currency()?;
    Ok(Json(
        state
            .alerts_service
            .restore(&body.alert_id, &timezone, &base_currency)
            .await?,
    ))
}

async fn get_alert_settings(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
) -> ApiResult<Json<AlertSettings>> {
    Ok(Json(state.alerts_service.settings().await?))
}

async fn update_alert_settings(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
    Json(settings): Json<AlertSettings>,
) -> ApiResult<Json<AlertSettings>> {
    Ok(Json(state.alerts_service.update_settings(settings).await?))
}

pub fn router<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/health/alerts", get(get_alerts))
        .route("/health/alerts/dismiss", post(dismiss_alert))
        .route("/health/alerts/restore", post(restore_alert))
        .route(
            "/health/alerts/settings",
            get(get_alert_settings).put(update_alert_settings),
        )
}
