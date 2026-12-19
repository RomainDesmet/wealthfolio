//! The spending accounts' debits one by one, as the Spending report counts them: the same
//! classification (transfers between the user's accounts left out), the same excluded
//! categories, split portions included. The Health Center's large-debit alert reads them.

use std::collections::{HashMap, HashSet};

use anyhow::{anyhow, Result};
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use wealthfolio_core::accounts::{account_supports_purpose, AccountPurpose};
use wealthfolio_core::activities::Activity;

use super::{AnalyticsService, SPENDING_TAXONOMY};
use crate::activity_allocations::{
    group_assignments, group_splits, AssignmentsByActivity, SplitsByActivity,
};
use crate::activity_classification::{
    activity_abs_amount, classify_activity_for_aggregation, decimal_to_f64, neutral_transfer_groups,
};
use crate::budget::service::category_meta;
use crate::cash_activities::service::refund_links::bank_label;
use crate::category_exclusions::{excluded_spending_native, ExclusionIndex};

/// One debit as the Spending report counts it, in its account's currency.
#[derive(Debug, Clone, PartialEq)]
pub struct SpendingDebit {
    pub activity_id: String,
    pub account_id: String,
    pub account_name: String,
    /// The local day.
    pub day: NaiveDate,
    /// The spending it counts, positive, converted to the account's currency.
    pub amount: f64,
    /// The account's currency.
    pub currency: String,
    /// The bank's text: the description, else the note.
    pub label: Option<String>,
}

/// What the debits are read against: each spending account's type, currency and name.
pub(crate) struct DebitAccounts {
    pub types: HashMap<String, String>,
    pub currencies: HashMap<String, String>,
    pub names: HashMap<String, String>,
}

impl AnalyticsService {
    /// The posted debits of the spending accounts between `start` and `end`, each with the
    /// spending the report counts for it (excluded categories taken out). A debit whose
    /// currency cannot be converted to its account's is left out.
    pub async fn spending_debits(
        &self,
        start: DateTime<Utc>,
        end: DateTime<Utc>,
        timezone: &str,
    ) -> Result<Vec<SpendingDebit>> {
        let settings = self.settings.get().await?;
        if !settings.enabled || settings.account_ids.is_empty() {
            return Ok(vec![]);
        }
        let account_repo = self.account_repo.clone();
        let activity_repo = self.activity_repo.clone();
        let taxonomy_service = self.taxonomy_service.clone();
        let account_ids = settings.account_ids.clone();
        // The repositories are synchronous: read them off the async workers.
        let (accounts, activities, neutral_groups, categories) =
            tokio::task::spawn_blocking(move || -> Result<_> {
                let accounts = account_repo
                    .list(None, Some(false), Some(&account_ids))
                    .map_err(|e| anyhow!(e.to_string()))?;
                let mut debit_accounts = DebitAccounts {
                    types: HashMap::new(),
                    currencies: HashMap::new(),
                    names: HashMap::new(),
                };
                for account in accounts
                    .into_iter()
                    .filter(|a| account_supports_purpose(&a.account_type, AccountPurpose::Spending))
                {
                    debit_accounts
                        .types
                        .insert(account.id.clone(), account.account_type);
                    debit_accounts
                        .currencies
                        .insert(account.id.clone(), account.currency);
                    debit_accounts.names.insert(account.id, account.name);
                }
                let ids: Vec<String> = debit_accounts.types.keys().cloned().collect();
                if ids.is_empty() {
                    return Ok((debit_accounts, vec![], HashSet::new(), vec![]));
                }
                let activities = activity_repo
                    .get_activities_by_account_ids_in_date_range(&ids, start, end)
                    .map_err(|e| anyhow!(e.to_string()))?;
                let refs: Vec<&Activity> = activities.iter().collect();
                let neutral = neutral_transfer_groups(
                    &refs,
                    &debit_accounts.types,
                    activity_repo.as_ref(),
                    account_repo.as_ref(),
                )
                .map_err(|e| anyhow!(e.to_string()))?;
                let categories = taxonomy_service
                    .get_taxonomy(SPENDING_TAXONOMY)
                    .map_err(|e| anyhow!(e.to_string()))?
                    .map(|taxonomy| taxonomy.categories)
                    .unwrap_or_default();
                Ok((debit_accounts, activities, neutral, categories))
            })
            .await??;
        if activities.is_empty() {
            return Ok(vec![]);
        }
        let ids: Vec<String> = activities.iter().map(|a| a.id.clone()).collect();
        let assignments = group_assignments(self.assignment_repo.list_for_activities(&ids).await?);
        let splits = group_splits(self.split_repo.list_for_activities(&ids).await?);
        let exclusions =
            ExclusionIndex::new(&settings.excluded_category_ids, &category_meta(&categories));
        let fx = self.fx_service.clone();
        let convert = move |amount: Decimal, from: &str, to: &str, day: NaiveDate| {
            crate::fx::convert(fx.as_ref(), amount, from, to, day)
        };
        Ok(spending_debits_of(
            &activities,
            &accounts,
            &neutral_groups,
            &assignments,
            &splits,
            &exclusions,
            &convert,
            timezone,
        ))
    }
}

/// The debits of `activities` as the report counts them; see
/// [`AnalyticsService::spending_debits`].
#[allow(clippy::too_many_arguments)]
pub(crate) fn spending_debits_of(
    activities: &[Activity],
    accounts: &DebitAccounts,
    neutral_groups: &HashSet<String>,
    assignments: &AssignmentsByActivity,
    splits: &SplitsByActivity,
    exclusions: &ExclusionIndex,
    convert: &dyn Fn(Decimal, &str, &str, NaiveDate) -> Option<Decimal>,
    timezone: &str,
) -> Vec<SpendingDebit> {
    activities
        .iter()
        .filter(|a| a.is_posted())
        .filter_map(|a| {
            let account_type = accounts.types.get(&a.account_id)?;
            let classification = classify_activity_for_aggregation(a, account_type, neutral_groups);
            let spent = classification.spending_amount(activity_abs_amount(a));
            if spent <= Decimal::ZERO {
                return None;
            }
            let counted = spent
                - excluded_spending_native(
                    &a.id,
                    SPENDING_TAXONOMY,
                    spent,
                    assignments,
                    splits,
                    exclusions,
                );
            if counted <= Decimal::ZERO {
                return None;
            }
            let day = wealthfolio_core::utils::time_utils::activity_date_in_user_timezone(
                a.activity_date,
                timezone,
            );
            let currency = accounts.currencies.get(&a.account_id)?;
            let amount = convert(counted, &a.currency, currency, day)?;
            Some(SpendingDebit {
                activity_id: a.id.clone(),
                account_id: a.account_id.clone(),
                account_name: accounts
                    .names
                    .get(&a.account_id)
                    .cloned()
                    .unwrap_or_default(),
                day,
                amount: decimal_to_f64(amount),
                currency: currency.clone(),
                label: bank_label(a).map(str::trim).map(str::to_string),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activity_assignments::ActivityTaxonomyAssignment;
    use chrono::TimeZone;
    use wealthfolio_core::activities::ActivityStatus;

    fn activity(id: &str, activity_type: &str, amount: i64, currency: &str) -> Activity {
        Activity {
            id: id.to_string(),
            account_id: "card".to_string(),
            asset_id: None,
            activity_type: activity_type.to_string(),
            activity_type_override: None,
            source_type: None,
            subtype: None,
            status: ActivityStatus::Posted,
            activity_date: Utc.with_ymd_and_hms(2026, 3, 10, 12, 0, 0).unwrap(),
            settlement_date: None,
            quantity: None,
            unit_price: None,
            amount: Some(Decimal::new(amount, 0)),
            fee: None,
            tax: None,
            currency: currency.to_string(),
            fx_rate: None,
            notes: Some("Label".to_string()),
            description: None,
            metadata: None,
            source_system: None,
            source_record_id: None,
            source_group_id: None,
            idempotency_key: None,
            import_run_id: None,
            is_user_modified: false,
            needs_review: false,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    fn assignment(activity_id: &str, category_id: &str) -> ActivityTaxonomyAssignment {
        ActivityTaxonomyAssignment {
            id: format!("assign-{activity_id}"),
            activity_id: activity_id.to_string(),
            taxonomy_id: SPENDING_TAXONOMY.to_string(),
            category_id: category_id.to_string(),
            weight: 10_000,
            source: "manual".to_string(),
            created_at: Utc::now().naive_utc(),
            updated_at: Utc::now().naive_utc(),
        }
    }

    fn accounts() -> DebitAccounts {
        DebitAccounts {
            types: HashMap::from([("card".to_string(), "CASH".to_string())]),
            currencies: HashMap::from([("card".to_string(), "EUR".to_string())]),
            names: HashMap::from([("card".to_string(), "Current account".to_string())]),
        }
    }

    /// One USD is two EUR here, whatever the day.
    fn double_usd(amount: Decimal, from: &str, to: &str, _: NaiveDate) -> Option<Decimal> {
        match (from, to) {
            (a, b) if a == b => Some(amount),
            ("USD", "EUR") => Some(amount * Decimal::from(2)),
            _ => None,
        }
    }

    #[test]
    fn debits_follow_the_report_exclusions_and_the_account_currency() {
        let activities = vec![
            activity("food", "WITHDRAWAL", 40, "EUR"),
            activity("travel", "WITHDRAWAL", 900, "EUR"),
            activity("abroad", "WITHDRAWAL", 100, "USD"),
            activity("salary", "DEPOSIT", 3_000, "EUR"),
            activity("unconvertible", "WITHDRAWAL", 100, "JPY"),
        ];
        let assignments = group_assignments(vec![
            assignment("food", "groceries"),
            assignment("travel", "travel"),
        ]);
        // The user leaves "travel" out of the Spending report: its debits never alert.
        let exclusions = ExclusionIndex::from_parent_pairs(
            &["travel".to_string()],
            [("travel", None), ("groceries", None)].into_iter(),
        );
        let debits = spending_debits_of(
            &activities,
            &accounts(),
            &HashSet::new(),
            &assignments,
            &SplitsByActivity::new(),
            &exclusions,
            &double_usd,
            "Europe/Paris",
        );
        let found: Vec<(&str, f64, &str)> = debits
            .iter()
            .map(|d| (d.activity_id.as_str(), d.amount, d.currency.as_str()))
            .collect();
        assert_eq!(found, [("food", 40.0, "EUR"), ("abroad", 200.0, "EUR")]);
        assert_eq!(debits[0].account_name, "Current account");
    }

    #[test]
    fn a_debit_is_labelled_by_its_bank_text() {
        let mut described = activity("described", "WITHDRAWAL", 40, "EUR");
        described.description = Some(" CARD SHOP 12/03 ".to_string());
        described.notes = Some("my note".to_string());
        let noted = activity("noted", "WITHDRAWAL", 30, "EUR");
        let debits = spending_debits_of(
            &[described, noted],
            &accounts(),
            &HashSet::new(),
            &AssignmentsByActivity::new(),
            &SplitsByActivity::new(),
            &ExclusionIndex::from_parent_pairs(&[], std::iter::empty()),
            &double_usd,
            "Europe/Paris",
        );
        let labels: Vec<Option<&str>> = debits.iter().map(|d| d.label.as_deref()).collect();
        assert_eq!(labels, [Some("CARD SHOP 12/03"), Some("Label")]);
    }

    #[test]
    fn a_transfer_between_the_users_spending_accounts_is_no_debit() {
        let mut out = activity("out", "TRANSFER_OUT", 500, "EUR");
        out.source_group_id = Some("pair".into());
        let neutral = HashSet::from(["pair".to_string()]);
        let debits = spending_debits_of(
            &[out],
            &accounts(),
            &neutral,
            &AssignmentsByActivity::new(),
            &SplitsByActivity::new(),
            &ExclusionIndex::empty(),
            &double_usd,
            "Europe/Paris",
        );
        assert!(debits.is_empty());
    }
}
