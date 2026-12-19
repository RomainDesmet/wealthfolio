//! Health Center alerts: computed on demand from the other screens' figures, kept a few
//! minutes, dismissed until their figure moves materially.

use crate::profiles::ProfileAccess;
use wealthfolio_spending::alerts::{AlertSettings, AlertsReport};

/// The alerts of the moment; `refresh` computes them again; `cached` (the badge) reads
/// only what was computed.
#[tauri::command]
pub async fn get_alerts(
    refresh: Option<bool>,
    cached: Option<bool>,
    state: ProfileAccess,
) -> Result<AlertsReport, String> {
    let context = state.context()?;
    let service = context.alerts_service();
    let (timezone, base_currency) = (context.get_timezone(), context.get_base_currency());
    if cached.unwrap_or(false) {
        service.cached_report(&timezone, &base_currency).await
    } else {
        service
            .report(&timezone, &base_currency, refresh.unwrap_or(false))
            .await
    }
    .map_err(|e| format!("Failed to compute the alerts: {e}"))
}

#[tauri::command]
pub async fn dismiss_alert(alert_id: String, state: ProfileAccess) -> Result<AlertsReport, String> {
    let context = state.context()?;
    context
        .alerts_service()
        .dismiss(
            &alert_id,
            &context.get_timezone(),
            &context.get_base_currency(),
        )
        .await
        .map_err(|e| format!("Failed to dismiss the alert: {e}"))
}

#[tauri::command]
pub async fn restore_alert(alert_id: String, state: ProfileAccess) -> Result<AlertsReport, String> {
    let context = state.context()?;
    context
        .alerts_service()
        .restore(
            &alert_id,
            &context.get_timezone(),
            &context.get_base_currency(),
        )
        .await
        .map_err(|e| format!("Failed to restore the alert: {e}"))
}

#[tauri::command]
pub async fn get_alert_settings(state: ProfileAccess) -> Result<AlertSettings, String> {
    let context = state.context()?;
    context
        .alerts_service()
        .settings()
        .await
        .map_err(|e| format!("Failed to read the alert settings: {e}"))
}

#[tauri::command]
pub async fn update_alert_settings(
    settings: AlertSettings,
    state: ProfileAccess,
) -> Result<AlertSettings, String> {
    let context = state.context()?;
    context
        .alerts_service()
        .update_settings(settings)
        .await
        .map_err(|e| format!("Failed to save the alert settings: {e}"))
}
