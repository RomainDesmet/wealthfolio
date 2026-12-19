//! The debt ratio (Holdings › Liabilities) and the financial profile (Insights › Overview).
use crate::profiles::ProfileAccess;
use wealthfolio_spending::financial_profile::{DebtRatio, FinancialProfile};

/// Monthly debt payments over monthly income.
#[tauri::command]
pub async fn get_debt_ratio(state: ProfileAccess) -> Result<DebtRatio, String> {
    let context = state.context()?;
    context
        .financial_profile_service()
        .debt_ratio(&context.get_timezone(), &context.get_base_currency())
        .await
        .map_err(|e| format!("Failed to compute the debt ratio: {}", e))
}

/// One line per figure, for all the accounts.
#[tauri::command]
pub async fn get_financial_profile(state: ProfileAccess) -> Result<FinancialProfile, String> {
    let context = state.context()?;
    context
        .financial_profile_service()
        .profile(&context.get_timezone(), &context.get_base_currency())
        .await
        .map_err(|e| format!("Failed to compute the financial profile: {}", e))
}
