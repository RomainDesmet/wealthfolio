use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[derive(Default)]
pub struct SpendingSettings {
    pub enabled: bool,
    pub account_ids: Vec<String>,
    #[serde(default)]
    pub excluded_category_ids: Vec<String>,
    /// Named account/category selections the spending views can apply.
    #[serde(default)]
    pub saved_filters: Vec<SpendingSavedFilter>,
}

/// A saved spending view filter: a whitelist of accounts and spending
/// categories. `None` keeps every account (or category), including ones added
/// later.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SpendingSavedFilter {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub account_ids: Option<Vec<String>>,
    /// Spending category ids (descendants included); `__uncategorized__`
    /// keeps uncategorized spend.
    #[serde(default)]
    pub category_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpendingSettingsUpdate {
    pub enabled: Option<bool>,
    pub account_ids: Option<Vec<String>>,
    pub excluded_category_ids: Option<Vec<String>>,
    #[serde(default)]
    pub saved_filters: Option<Vec<SpendingSavedFilter>>,
}
