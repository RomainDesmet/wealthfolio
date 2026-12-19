use crate::profiles::ProfileAccess;

use chrono::NaiveDate;
use wealthfolio_core::envelopes::{
    AccountEnvelopeOverview, EnvelopeFacts, EnvelopeRule, EnvelopeRuleSet,
};

#[tauri::command]
pub async fn get_account_envelopes(
    state: ProfileAccess,
) -> Result<Vec<AccountEnvelopeOverview>, String> {
    let context = state.context()?;
    context
        .envelope_service()
        .get_overviews()
        .map_err(|e| format!("Failed to load envelopes: {}", e))
}

#[tauri::command]
pub async fn get_account_envelope(
    account_id: String,
    state: ProfileAccess,
) -> Result<AccountEnvelopeOverview, String> {
    let context = state.context()?;
    context
        .envelope_service()
        .get_account_overview(&account_id)
        .map_err(|e| format!("Failed to load the envelope: {}", e))
}

#[tauri::command]
pub async fn save_account_envelope(
    account_id: String,
    facts: EnvelopeFacts,
    state: ProfileAccess,
) -> Result<AccountEnvelopeOverview, String> {
    let context = state.context()?;
    context
        .envelope_service()
        .save_envelope(&account_id, facts)
        .await
        .map_err(|e| format!("Failed to save the envelope: {}", e))
}

#[tauri::command]
pub async fn delete_account_envelope(
    account_id: String,
    state: ProfileAccess,
) -> Result<(), String> {
    let context = state.context()?;
    context
        .envelope_service()
        .delete_envelope(&account_id)
        .await
        .map_err(|e| format!("Failed to remove the envelope: {}", e))
}

#[tauri::command]
pub async fn get_envelope_rules(state: ProfileAccess) -> Result<Vec<EnvelopeRule>, String> {
    let context = state.context()?;
    context
        .envelope_service()
        .get_rules()
        .map_err(|e| format!("Failed to load envelope rules: {}", e))
}

#[tauri::command]
pub async fn save_envelope_rule_set(
    set: EnvelopeRuleSet,
    state: ProfileAccess,
) -> Result<Vec<EnvelopeRule>, String> {
    let context = state.context()?;
    context
        .envelope_service()
        .save_rule_set(set)
        .await
        .map_err(|e| format!("Failed to save envelope rules: {}", e))
}

#[tauri::command]
pub async fn delete_envelope_rule_set(
    effective_from: NaiveDate,
    state: ProfileAccess,
) -> Result<Vec<EnvelopeRule>, String> {
    let context = state.context()?;
    context
        .envelope_service()
        .delete_rule_set(effective_from)
        .await
        .map_err(|e| format!("Failed to delete envelope rules: {}", e))
}
