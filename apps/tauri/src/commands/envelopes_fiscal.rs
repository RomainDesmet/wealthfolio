use crate::profiles::ProfileAccess;

use rust_decimal::Decimal;
use wealthfolio_core::envelopes::{
    AssetOngoingCharges, FiscalOverview, FiscalSettings, ProviderChargesRead,
};

#[tauri::command]
pub async fn get_envelope_fiscal_overview(
    assumed_return_pct: Option<Decimal>,
    state: ProfileAccess,
) -> Result<FiscalOverview, String> {
    let context = state.context()?;
    context
        .envelope_service()
        .get_fiscal_overview(assumed_return_pct)
        .await
        .map_err(|e| format!("Failed to load latent tax and fees: {}", e))
}

#[tauri::command]
pub async fn save_envelope_fiscal_settings(
    settings: FiscalSettings,
    state: ProfileAccess,
) -> Result<FiscalSettings, String> {
    let context = state.context()?;
    context
        .envelope_service()
        .save_fiscal_settings(settings)
        .await
        .map_err(|e| format!("Failed to save the settings: {}", e))
}

#[tauri::command]
pub async fn get_asset_ongoing_charges(
    asset_id: String,
    state: ProfileAccess,
) -> Result<AssetOngoingCharges, String> {
    let context = state.context()?;
    context
        .envelope_service()
        .get_asset_ongoing_charges(&asset_id)
        .map_err(|e| format!("Failed to load the ongoing charges: {}", e))
}

#[tauri::command]
pub async fn save_asset_ongoing_charges(
    asset_id: String,
    ongoing_charges_pct: Option<Decimal>,
    state: ProfileAccess,
) -> Result<AssetOngoingCharges, String> {
    let context = state.context()?;
    context
        .envelope_service()
        .save_asset_ongoing_charges(&asset_id, ongoing_charges_pct)
        .await
        .map_err(|e| format!("Failed to save the ongoing charges: {}", e))
}

#[tauri::command]
pub async fn read_provider_ongoing_charges(
    asset_ids: Option<Vec<String>>,
    state: ProfileAccess,
) -> Result<ProviderChargesRead, String> {
    let context = state.context()?;
    context
        .envelope_service()
        .read_provider_ongoing_charges(asset_ids)
        .await
        .map_err(|e| format!("Failed to read the provider's ongoing charges: {}", e))
}
