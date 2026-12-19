//! The debt ratio (Holdings › Liabilities) and the financial profile (Insights › Overview).
use std::sync::Arc;

use axum::{routing::get, Json, Router};
use wealthfolio_spending::financial_profile::{DebtRatio, FinancialProfile};

use crate::{error::ApiResult, main_lib::AppState};

/// GET /financial-profile/debt-ratio — monthly debt payments over monthly income.
async fn get_debt_ratio(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
) -> ApiResult<Json<DebtRatio>> {
    let timezone = state.timezone()?;
    let base_currency = state.base_currency()?;
    Ok(Json(
        state
            .financial_profile_service
            .debt_ratio(&timezone, &base_currency)
            .await?,
    ))
}

/// GET /financial-profile — one line per figure, for all the accounts.
async fn get_financial_profile(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
) -> ApiResult<Json<FinancialProfile>> {
    let timezone = state.timezone()?;
    let base_currency = state.base_currency()?;
    Ok(Json(
        state
            .financial_profile_service
            .profile(&timezone, &base_currency)
            .await?,
    ))
}

pub fn router<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/financial-profile", get(get_financial_profile))
        .route("/financial-profile/debt-ratio", get(get_debt_ratio))
}
