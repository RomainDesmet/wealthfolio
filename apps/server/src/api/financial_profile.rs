//! The debt ratio (Holdings › Liabilities) and the financial profile (Insights › Overview).
use std::future::Future;
use std::sync::Arc;

use axum::{routing::get, Json, Router};
use wealthfolio_spending::financial_profile::{DebtRatio, FinancialProfile};

use crate::{
    error::{ApiError, ApiResult},
    main_lib::AppState,
};

/// Runs `task` on a blocking thread: its repositories read the database synchronously, and a
/// profile reads several sources at once, which would hold an async worker of the server.
async fn off_the_async_workers<T, F, Fut>(task: F) -> ApiResult<T>
where
    T: Send + 'static,
    F: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = anyhow::Result<T>>,
{
    let runtime = tokio::runtime::Handle::current();
    tokio::task::spawn_blocking(move || runtime.block_on(task()))
        .await
        .map_err(|error| ApiError::Internal(format!("Financial profile task failed: {error}")))?
        .map_err(Into::into)
}

/// GET /financial-profile/debt-ratio — monthly debt payments over monthly income.
async fn get_debt_ratio(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
) -> ApiResult<Json<DebtRatio>> {
    let timezone = state.timezone()?;
    let base_currency = state.base_currency()?;
    let service = state.financial_profile_service.clone();
    let ratio = off_the_async_workers(move || async move {
        service.debt_ratio(&timezone, &base_currency).await
    })
    .await?;
    Ok(Json(ratio))
}

/// GET /financial-profile — one line per figure, for all the accounts.
async fn get_financial_profile(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
) -> ApiResult<Json<FinancialProfile>> {
    let timezone = state.timezone()?;
    let base_currency = state.base_currency()?;
    let service = state.financial_profile_service.clone();
    let profile =
        off_the_async_workers(
            move || async move { service.profile(&timezone, &base_currency).await },
        )
        .await?;
    Ok(Json(profile))
}

pub fn router<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/financial-profile", get(get_financial_profile))
        .route("/financial-profile/debt-ratio", get(get_debt_ratio))
}
