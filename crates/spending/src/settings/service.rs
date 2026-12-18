use std::sync::Arc;

use anyhow::Result;
use tokio::sync::Mutex;

use super::model::{SpendingSavedFilter, SpendingSettings, SpendingSettingsUpdate};
use super::traits::SpendingSettingsRepositoryTrait;
use super::{
    SETTING_KEY_ACCOUNT_IDS, SETTING_KEY_ENABLED, SETTING_KEY_EXCLUDED_CATEGORY_IDS,
    SETTING_KEY_SAVED_FILTERS,
};

/// Longest saved filter name, in characters.
const SAVED_FILTER_NAME_MAX_CHARS: usize = 80;

pub struct SpendingSettingsService {
    repo: Arc<dyn SpendingSettingsRepositoryTrait>,
    op_lock: Arc<Mutex<()>>,
}

impl SpendingSettingsService {
    pub fn new(repo: Arc<dyn SpendingSettingsRepositoryTrait>) -> Self {
        Self {
            repo,
            op_lock: Arc::new(Mutex::new(())),
        }
    }

    pub async fn get(&self) -> Result<SpendingSettings> {
        let _guard = self.op_lock.lock().await;
        self.read_settings().await
    }

    async fn read_settings(&self) -> Result<SpendingSettings> {
        let enabled = self
            .repo
            .get_setting(SETTING_KEY_ENABLED)
            .await?
            .map(|s| s == "true")
            .unwrap_or(false);

        let account_ids = self
            .repo
            .get_setting(SETTING_KEY_ACCOUNT_IDS)
            .await?
            .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
            .unwrap_or_default();

        let excluded_category_ids = self
            .repo
            .get_setting(SETTING_KEY_EXCLUDED_CATEGORY_IDS)
            .await?
            .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
            .unwrap_or_default();

        let saved_filters = self
            .repo
            .get_setting(SETTING_KEY_SAVED_FILTERS)
            .await?
            .and_then(
                |raw| match serde_json::from_str::<Vec<SpendingSavedFilter>>(&raw) {
                    Ok(filters) => Some(filters),
                    Err(error) => {
                        log::warn!("Ignoring unreadable {SETTING_KEY_SAVED_FILTERS}: {error}");
                        None
                    }
                },
            )
            .unwrap_or_default();

        Ok(SpendingSettings {
            enabled,
            account_ids,
            excluded_category_ids,
            saved_filters,
        })
    }

    pub async fn update(&self, patch: SpendingSettingsUpdate) -> Result<SpendingSettings> {
        let (_, after) = self.update_with_previous(patch).await?;
        Ok(after)
    }

    pub async fn update_with_previous(
        &self,
        patch: SpendingSettingsUpdate,
    ) -> Result<(SpendingSettings, SpendingSettings)> {
        let _guard = self.op_lock.lock().await;
        let before = self.read_settings().await?;
        let mut values = Vec::new();
        if let Some(enabled) = patch.enabled {
            values.push((
                SETTING_KEY_ENABLED.to_string(),
                (if enabled { "true" } else { "false" }).to_string(),
            ));
        }
        if let Some(ids) = patch.account_ids {
            let json = serde_json::to_string(&ids)?;
            values.push((SETTING_KEY_ACCOUNT_IDS.to_string(), json));
        }
        if let Some(mut ids) = patch.excluded_category_ids {
            // Stable payloads keep device-sync diffs deterministic.
            ids.sort();
            ids.dedup();
            let json = serde_json::to_string(&ids)?;
            values.push((SETTING_KEY_EXCLUDED_CATEGORY_IDS.to_string(), json));
        }
        if let Some(filters) = patch.saved_filters {
            let json = serde_json::to_string(&normalize_saved_filters(filters)?)?;
            values.push((SETTING_KEY_SAVED_FILTERS.to_string(), json));
        }
        if !values.is_empty() {
            self.repo.set_settings(values).await?;
        }
        let after = self.read_settings().await?;
        Ok((before, after))
    }

    /// Auto-include a new CASH account in the spending-tracked set when spending
    /// is enabled. No-op when disabled.
    pub async fn auto_include_account(&self, account_id: &str) -> Result<()> {
        let _guard = self.op_lock.lock().await;
        let mut current = self.read_settings().await?;
        if !current.enabled {
            return Ok(());
        }
        if !current.account_ids.iter().any(|id| id == account_id) {
            current.account_ids.push(account_id.to_string());
            let json = serde_json::to_string(&current.account_ids)?;
            self.repo
                .set_setting(SETTING_KEY_ACCOUNT_IDS, &json)
                .await?;
        }
        Ok(())
    }
}

/// Trims names and de-duplicates ids so the stored list stays well formed;
/// rejects filters without an id or a name, and repeated filter ids.
fn normalize_saved_filters(filters: Vec<SpendingSavedFilter>) -> Result<Vec<SpendingSavedFilter>> {
    let mut seen = std::collections::HashSet::new();
    filters
        .into_iter()
        .map(|filter| {
            let id = filter.id.trim().to_string();
            let name = filter.name.trim().to_string();
            anyhow::ensure!(!id.is_empty(), "A saved filter needs an id");
            anyhow::ensure!(!name.is_empty(), "A saved filter needs a name");
            anyhow::ensure!(
                name.chars().count() <= SAVED_FILTER_NAME_MAX_CHARS,
                "A saved filter name is limited to {SAVED_FILTER_NAME_MAX_CHARS} characters"
            );
            anyhow::ensure!(seen.insert(id.clone()), "Saved filter ids must be unique");
            Ok(SpendingSavedFilter {
                id,
                name,
                account_ids: filter.account_ids.map(dedup_ids),
                category_ids: filter.category_ids.map(dedup_ids),
                hide_linked_refunds: filter.hide_linked_refunds,
            })
        })
        .collect()
}

fn dedup_ids(mut ids: Vec<String>) -> Vec<String> {
    ids.sort();
    ids.dedup();
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filter(id: &str, name: &str) -> SpendingSavedFilter {
        SpendingSavedFilter {
            id: id.to_string(),
            name: name.to_string(),
            account_ids: Some(vec!["b".to_string(), "a".to_string(), "b".to_string()]),
            category_ids: None,
            hide_linked_refunds: true,
        }
    }

    #[test]
    fn saved_filters_are_trimmed_and_ids_deduplicated() {
        let filters = normalize_saved_filters(vec![filter(" f1 ", "  Courses  ")]).unwrap();
        assert_eq!(filters[0].id, "f1");
        assert_eq!(filters[0].name, "Courses");
        assert_eq!(
            filters[0].account_ids,
            Some(vec!["a".to_string(), "b".to_string()])
        );
        assert_eq!(filters[0].category_ids, None);
        assert!(filters[0].hide_linked_refunds);
    }

    #[test]
    fn saved_filters_without_the_refund_flag_list_linked_refunds() {
        let filters: Vec<SpendingSavedFilter> =
            serde_json::from_str(r#"[{"id":"f1","name":"Courses","accountIds":null}]"#).unwrap();
        assert!(!filters[0].hide_linked_refunds);
    }

    #[test]
    fn saved_filters_reject_blank_names_and_repeated_ids() {
        assert!(normalize_saved_filters(vec![filter("f1", "   ")]).is_err());
        assert!(normalize_saved_filters(vec![filter("f1", "A"), filter("f1", "B")]).is_err());
        let long_name = "x".repeat(SAVED_FILTER_NAME_MAX_CHARS + 1);
        assert!(normalize_saved_filters(vec![filter("f1", &long_name)]).is_err());
    }
}
