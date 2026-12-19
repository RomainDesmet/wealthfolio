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

    /// Applies one reviewed saved filter change: a creation (`expected` is
    /// `None`), a replacement, or a deletion (`proposed` is `None`). The stored
    /// filter must still equal `expected` (or be absent for a creation) when the
    /// change is written, so a concurrent edit is rejected instead of being
    /// overwritten. Other filters keep their order; a new one goes last.
    pub async fn apply_saved_filter_change(
        &self,
        expected: Option<SpendingSavedFilter>,
        proposed: Option<SpendingSavedFilter>,
    ) -> Result<SpendingSettings> {
        let id = match (&expected, &proposed) {
            (Some(expected), Some(proposed)) => {
                anyhow::ensure!(
                    expected.id == proposed.id,
                    "A saved filter change keeps the filter id"
                );
                expected.id.clone()
            }
            (Some(filter), None) | (None, Some(filter)) => filter.id.clone(),
            (None, None) => anyhow::bail!("A saved filter change needs a filter"),
        };
        let proposed_name = proposed
            .as_ref()
            .map(|filter| filter.name.trim().to_lowercase());
        let _guard = self.op_lock.lock().await;
        let mut filters = self.read_settings().await?.saved_filters;
        let position = filters.iter().position(|filter| filter.id == id);
        // Checked again under the lock: two reviewed creations of the same name
        // may both have passed their review.
        if let Some(name) = &proposed_name {
            anyhow::ensure!(
                !filters
                    .iter()
                    .any(|other| other.id != id && other.name.trim().to_lowercase() == *name),
                "Another saved filter already has this name"
            );
        }
        anyhow::ensure!(
            position.map(|index| &filters[index]) == expected.as_ref(),
            "The saved filter changed since it was reviewed"
        );
        match (position, proposed) {
            (Some(index), Some(filter)) => filters[index] = filter,
            (Some(index), None) => {
                filters.remove(index);
            }
            (None, Some(filter)) => filters.push(filter),
            (None, None) => unreachable!("checked above"),
        }
        let json = serde_json::to_string(&normalize_saved_filters(filters)?)?;
        self.repo
            .set_setting(SETTING_KEY_SAVED_FILTERS, &json)
            .await?;
        self.read_settings().await
    }

    /// Replaces the excluded spending categories after review: the stored list
    /// must still equal `expected` (order and repeats aside) when the change is
    /// written, so a concurrent edit is rejected instead of being overwritten.
    pub async fn apply_excluded_categories_change(
        &self,
        expected: Vec<String>,
        proposed: Vec<String>,
    ) -> Result<SpendingSettings> {
        let _guard = self.op_lock.lock().await;
        let current = self.read_settings().await?.excluded_category_ids;
        anyhow::ensure!(
            dedup_ids(current) == dedup_ids(expected),
            "The excluded categories changed since they were reviewed"
        );
        let json = serde_json::to_string(&dedup_ids(proposed))?;
        self.repo
            .set_setting(SETTING_KEY_EXCLUDED_CATEGORY_IDS, &json)
            .await?;
        self.read_settings().await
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

    #[derive(Default)]
    struct MemoryRepo(std::sync::Mutex<std::collections::HashMap<String, String>>);

    #[async_trait::async_trait]
    impl SpendingSettingsRepositoryTrait for MemoryRepo {
        async fn get_setting(&self, key: &str) -> Result<Option<String>> {
            Ok(self.0.lock().unwrap().get(key).cloned())
        }
        async fn set_setting(&self, key: &str, value: &str) -> Result<()> {
            self.0
                .lock()
                .unwrap()
                .insert(key.to_string(), value.to_string());
            Ok(())
        }
        async fn set_settings(&self, values: Vec<(String, String)>) -> Result<()> {
            self.0.lock().unwrap().extend(values);
            Ok(())
        }
    }

    #[tokio::test]
    async fn reviewed_saved_filter_changes_create_replace_and_delete() {
        let service = SpendingSettingsService::new(Arc::new(MemoryRepo::default()));
        let first = filter("f1", "Courses");
        let saved = service
            .apply_saved_filter_change(None, Some(first.clone()))
            .await
            .unwrap();
        let stored = saved.saved_filters[0].clone();
        assert_eq!(stored.account_ids, Some(vec!["a".into(), "b".into()]));
        service
            .apply_saved_filter_change(None, Some(filter("f2", "Impôts")))
            .await
            .unwrap();

        let renamed = SpendingSavedFilter {
            name: "Quotidien".into(),
            ..stored.clone()
        };
        let saved = service
            .apply_saved_filter_change(Some(stored.clone()), Some(renamed.clone()))
            .await
            .unwrap();
        let names: Vec<_> = saved
            .saved_filters
            .iter()
            .map(|f| f.name.as_str())
            .collect();
        assert_eq!(names, ["Quotidien", "Impôts"], "order is kept");

        let saved = service
            .apply_saved_filter_change(Some(renamed), None)
            .await
            .unwrap();
        assert_eq!(saved.saved_filters.len(), 1);
        assert_eq!(saved.saved_filters[0].id, "f2");
    }

    #[tokio::test]
    async fn reviewed_saved_filter_changes_reject_stale_reviews() {
        let service = SpendingSettingsService::new(Arc::new(MemoryRepo::default()));
        let saved = service
            .apply_saved_filter_change(None, Some(filter("f1", "Courses")))
            .await
            .unwrap();
        let stored = saved.saved_filters[0].clone();
        // A creation must not replace an existing filter with the same id.
        assert!(service
            .apply_saved_filter_change(None, Some(filter("f1", "Other")))
            .await
            .is_err());
        // An edit reviewed against an older state is rejected.
        let stale = SpendingSavedFilter {
            name: "Old name".into(),
            ..stored.clone()
        };
        assert!(service
            .apply_saved_filter_change(Some(stale.clone()), Some(stored.clone()))
            .await
            .is_err());
        assert!(service
            .apply_saved_filter_change(Some(stale), None)
            .await
            .is_err());
        // A filter id cannot change, and a change needs a filter.
        assert!(service
            .apply_saved_filter_change(Some(stored.clone()), Some(filter("f9", "Courses")))
            .await
            .is_err());
        assert!(service.apply_saved_filter_change(None, None).await.is_err());
        // Blank names are rejected by the shared normalization.
        assert!(service
            .apply_saved_filter_change(None, Some(filter("f2", "  ")))
            .await
            .is_err());
        // A second filter cannot take a name already used, whatever its case.
        assert!(service
            .apply_saved_filter_change(None, Some(filter("f2", " courses ")))
            .await
            .is_err());
        assert_eq!(service.get().await.unwrap().saved_filters, vec![stored]);
    }

    #[tokio::test]
    async fn excluded_categories_change_only_from_the_reviewed_list() {
        let service = SpendingSettingsService::new(Arc::new(MemoryRepo::default()));
        let saved = service
            .apply_excluded_categories_change(vec![], vec!["b".into(), "a".into(), "b".into()])
            .await
            .unwrap();
        assert_eq!(saved.excluded_category_ids, vec!["a", "b"]);
        // Reviewed against an older list: rejected, nothing written.
        assert!(service
            .apply_excluded_categories_change(vec!["a".into()], vec![])
            .await
            .is_err());
        let saved = service
            .apply_excluded_categories_change(vec!["b".into(), "a".into()], vec![])
            .await
            .unwrap();
        assert!(saved.excluded_category_ids.is_empty());
    }

    #[test]
    fn saved_filters_reject_blank_names_and_repeated_ids() {
        assert!(normalize_saved_filters(vec![filter("f1", "   ")]).is_err());
        assert!(normalize_saved_filters(vec![filter("f1", "A"), filter("f1", "B")]).is_err());
        let long_name = "x".repeat(SAVED_FILTER_NAME_MAX_CHARS + 1);
        assert!(normalize_saved_filters(vec![filter("f1", &long_name)]).is_err());
    }

    fn service(enabled: bool, account_ids: &[&str]) -> SpendingSettingsService {
        let repo = MemoryRepo::default();
        repo.0.lock().unwrap().extend([
            (SETTING_KEY_ENABLED.to_string(), enabled.to_string()),
            (
                SETTING_KEY_ACCOUNT_IDS.to_string(),
                serde_json::to_string(account_ids).expect("ids"),
            ),
        ]);
        SpendingSettingsService::new(Arc::new(repo))
    }

    #[tokio::test]
    async fn auto_include_adds_the_account_once_while_spending_is_on() {
        let settings = service(true, &["checking"]);

        settings
            .auto_include_account("card")
            .await
            .expect("include");
        settings
            .auto_include_account("card")
            .await
            .expect("include again");

        assert_eq!(
            settings.get().await.expect("settings").account_ids,
            ["checking", "card"]
        );
    }

    #[tokio::test]
    async fn auto_include_leaves_spending_alone_while_it_is_off() {
        let settings = service(false, &["checking"]);

        settings
            .auto_include_account("card")
            .await
            .expect("include");

        assert_eq!(
            settings.get().await.expect("settings").account_ids,
            ["checking"]
        );
    }
}
