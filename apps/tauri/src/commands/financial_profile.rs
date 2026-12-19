//! The debt ratio (Holdings › Liabilities) and the financial profile (Insights › Overview).
use std::future::Future;

use crate::profiles::ProfileAccess;
use wealthfolio_spending::financial_profile::{DebtRatio, FinancialProfile};

/// Runs `task` on a blocking thread: its repositories read the database synchronously, and a
/// profile reads several sources at once, which would hold an async worker.
async fn off_the_async_workers<T, F, Fut>(task: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = Result<T, String>>,
{
    let runtime = tokio::runtime::Handle::current();
    tauri::async_runtime::spawn_blocking(move || runtime.block_on(task()))
        .await
        .map_err(|e| format!("Financial profile task failed: {}", e))?
}

/// Monthly debt payments over monthly income.
#[tauri::command]
pub async fn get_debt_ratio(state: ProfileAccess) -> Result<DebtRatio, String> {
    let context = state.context()?;
    let service = context.financial_profile_service();
    let (timezone, base_currency) = (context.get_timezone(), context.get_base_currency());
    off_the_async_workers(move || async move {
        service
            .debt_ratio(&timezone, &base_currency)
            .await
            .map_err(|e| format!("Failed to compute the debt ratio: {}", e))
    })
    .await
}

/// One line per figure, for all the accounts.
#[tauri::command]
pub async fn get_financial_profile(state: ProfileAccess) -> Result<FinancialProfile, String> {
    let context = state.context()?;
    let service = context.financial_profile_service();
    let (timezone, base_currency) = (context.get_timezone(), context.get_base_currency());
    off_the_async_workers(move || async move {
        service
            .profile(&timezone, &base_currency)
            .await
            .map_err(|e| format!("Failed to compute the financial profile: {}", e))
    })
    .await
}
