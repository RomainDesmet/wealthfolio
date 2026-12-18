//! Refund ↔ purchase links on the Spending accounts: listing them, finding
//! the purchases a refund could pay back, linking and unlinking.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use chrono::Duration;
use rust_decimal::Decimal;
use wealthfolio_core::activities::Activity;

use super::{CashActivityService, TargetAccounts, SPENDING_TAXONOMY};
use crate::activity_classification::{
    activity_abs_amount, classify_activity_for_aggregation, decimal_to_f64,
    neutral_transfer_groups, SpendingClassification,
};
use crate::error::SpendingError;
use crate::refund_links::{
    allocate_proportionally, refund_original_ids, RefundLink, RefundLinkCandidate,
    RefundLinkCandidatesRequest, RefundLinkLine, RefundLinkOriginal, MAX_REFUND_ORIGINALS,
};

const DEFAULT_CANDIDATE_LIMIT: usize = 40;
const MAX_CANDIDATE_LIMIT: usize = 200;
/// Without a search, purchases from the year before the refund are offered.
const CANDIDATE_WINDOW_DAYS: i64 = 365;

/// Every activity on the Spending accounts, with what classifies it.
pub(super) struct RefundContext {
    activities: Vec<Activity>,
    account_types: HashMap<String, String>,
    transfer_groups: HashSet<String>,
}

impl RefundContext {
    fn scope(&self) -> RefundScope<'_> {
        RefundScope::new(&self.activities, &self.account_types, &self.transfer_groups)
    }
}

/// Activities of the Spending accounts read as refunds and purchases.
pub(super) struct RefundScope<'a> {
    activities: &'a [Activity],
    account_types: &'a HashMap<String, String>,
    transfer_groups: &'a HashSet<String>,
}

impl<'a> RefundScope<'a> {
    pub(super) fn new(
        activities: &'a [Activity],
        account_types: &'a HashMap<String, String>,
        transfer_groups: &'a HashSet<String>,
    ) -> Self {
        Self {
            activities,
            account_types,
            transfer_groups,
        }
    }

    fn classification(&self, activity: &Activity) -> SpendingClassification {
        self.account_types
            .get(&activity.account_id)
            .map(|account_type| {
                classify_activity_for_aggregation(activity, account_type, self.transfer_groups)
            })
            .unwrap_or(SpendingClassification::Ignored)
    }

    fn is_refund(&self, activity: &Activity) -> bool {
        self.classification(activity) == SpendingClassification::ExpenseRefund
    }

    fn is_purchase(&self, activity: &Activity) -> bool {
        self.classification(activity) == SpendingClassification::Expense
    }

    fn by_id(&self) -> HashMap<&'a str, &'a Activity> {
        self.activities.iter().map(|a| (a.id.as_str(), a)).collect()
    }

    /// The links whose refund and at least one purchase are still on the
    /// Spending accounts, as refunds and purchases. A purchase that left
    /// (deleted, or its account left Spending) is skipped.
    pub(super) fn links(&self) -> Vec<RefundLink> {
        let by_id = self.by_id();
        self.activities
            .iter()
            .filter(|activity| self.is_refund(activity))
            .filter_map(|refund| {
                let originals: Vec<&Activity> = refund_original_ids(refund)
                    .iter()
                    .filter_map(|id| by_id.get(id.as_str()).copied())
                    .filter(|purchase| self.is_purchase(purchase))
                    .collect();
                if originals.is_empty() {
                    return None;
                }
                let weights: Vec<(usize, Decimal)> = originals
                    .iter()
                    .enumerate()
                    .map(|(index, purchase)| (index, activity_abs_amount(purchase)))
                    .collect();
                let parts: HashMap<usize, Decimal> =
                    allocate_proportionally(activity_abs_amount(refund), &weights)
                        .into_iter()
                        .collect();
                Some(RefundLink {
                    refund: line(refund),
                    originals: originals
                        .iter()
                        .enumerate()
                        .map(|(index, purchase)| RefundLinkOriginal {
                            line: line(purchase),
                            refunded: decimal_to_f64(
                                parts.get(&index).copied().unwrap_or(Decimal::ZERO),
                            ),
                        })
                        .collect(),
                })
            })
            .collect()
    }

    /// Ids of the refunds a link currently ties to a purchase.
    pub(super) fn linked_refund_ids(&self) -> HashSet<String> {
        self.links()
            .into_iter()
            .map(|link| link.refund.id)
            .collect()
    }
}

fn line(activity: &Activity) -> RefundLinkLine {
    RefundLinkLine {
        id: activity.id.clone(),
        account_id: activity.account_id.clone(),
        activity_date: activity.activity_date,
        notes: activity.notes.clone(),
        amount: decimal_to_f64(activity_abs_amount(activity)),
        currency: activity.currency.clone(),
    }
}

/// Words of a label that can name a merchant: three letters or more, not a
/// number, not one of the words banks put on every line.
fn merchant_words(notes: Option<&str>) -> HashSet<String> {
    const NOISE: &[&str] = &[
        "achat",
        "avoir",
        "carte",
        "card",
        "cb",
        "cheque",
        "date",
        "facture",
        "france",
        "frais",
        "paiement",
        "payment",
        "prlv",
        "purchase",
        "refund",
        "remb",
        "rembt",
        "remboursement",
        "retour",
        "sepa",
        "the",
        "and",
        "des",
        "les",
        "pour",
        "par",
        "sur",
        "une",
        "vir",
        "virement",
        "www",
        "com",
    ];
    notes
        .unwrap_or_default()
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() >= 3)
        .filter(|word| !word.chars().all(|c| c.is_ascii_digit()))
        .filter(|word| !NOISE.contains(word))
        .map(str::to_string)
        .collect()
}

/// How well a purchase matches a refund, higher first: a shared merchant
/// word counts most, then an amount at or just above the refund's, then
/// recency and the same account.
fn candidate_score(refund: &Activity, purchase: &Activity, refund_words: &HashSet<String>) -> f64 {
    let words = merchant_words(purchase.notes.as_deref());
    let merchant = if refund_words.is_empty() {
        0.0
    } else {
        refund_words.intersection(&words).count() as f64 / refund_words.len() as f64
    };
    let refund_amount = decimal_to_f64(activity_abs_amount(refund));
    let purchase_amount = decimal_to_f64(activity_abs_amount(purchase));
    let amount = if refund_amount <= 0.0 || purchase_amount <= 0.0 {
        0.0
    } else if purchase_amount >= refund_amount {
        refund_amount / purchase_amount
    } else {
        // A purchase smaller than the refund is only part of what it pays back.
        0.5 * purchase_amount / refund_amount
    };
    let days = (refund.activity_date - purchase.activity_date)
        .num_days()
        .max(0) as f64;
    let recency = (1.0 - days / CANDIDATE_WINDOW_DAYS as f64).max(0.0);
    let same_account = if refund.account_id == purchase.account_id {
        0.5
    } else {
        0.0
    };
    3.0 * merchant + 2.0 * amount + recency + same_account
}

impl CashActivityService {
    pub(super) async fn refund_context(&self) -> Result<Option<RefundContext>> {
        let s = self.settings.get().await?;
        if !s.enabled || s.account_ids.is_empty() {
            return Ok(None);
        }
        let TargetAccounts {
            ids,
            types: account_types,
            ..
        } = self.resolve_target_accounts(None, &s.account_ids)?;
        if ids.is_empty() {
            return Ok(None);
        }
        let activities = self
            .activity_repo
            .get_activities_by_account_ids(&ids)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        let context: Vec<&Activity> = activities.iter().collect();
        let transfer_groups = neutral_transfer_groups(
            &context,
            &account_types,
            self.activity_repo.as_ref(),
            self.account_repo.as_ref(),
        )?;
        Ok(Some(RefundContext {
            activities,
            account_types,
            transfer_groups,
        }))
    }

    /// Every linked refund on the Spending accounts with the purchases it
    /// pays back, and the part of it each purchase gets.
    pub async fn refund_links(&self) -> Result<Vec<RefundLink>> {
        Ok(self
            .refund_context()
            .await?
            .map(|context| context.scope().links())
            .unwrap_or_default())
    }

    /// Purchases the refund could pay back, best match first: the ones it is
    /// linked to, then those of its currency, before it, that share its
    /// merchant or come close to its amount.
    pub async fn refund_link_candidates(
        &self,
        req: RefundLinkCandidatesRequest,
    ) -> Result<Vec<RefundLinkCandidate>> {
        let Some(context) = self.refund_context().await? else {
            return Ok(Vec::new());
        };
        let scope = context.scope();
        let by_id = scope.by_id();
        let refund = *by_id
            .get(req.refund_id.as_str())
            .ok_or(SpendingError::ActivityNotFound)?;
        if !scope.is_refund(refund) {
            return Err(not_a_refund());
        }
        let linked: HashSet<String> = refund_original_ids(refund).into_iter().collect();
        let refunded_elsewhere: HashMap<String, f64> = scope
            .links()
            .into_iter()
            .filter(|link| link.refund.id != refund.id)
            .flat_map(|link| link.originals)
            .fold(HashMap::new(), |mut totals, original| {
                *totals.entry(original.line.id).or_insert(0.0) += original.refunded;
                totals
            });

        let needle = req
            .search
            .as_deref()
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty());
        // A purchase dated later the same day is still "before" it.
        let latest = refund.activity_date + Duration::days(1);
        let earliest = refund.activity_date - Duration::days(CANDIDATE_WINDOW_DAYS);
        let refund_words = merchant_words(refund.notes.as_deref());
        let mut candidates: Vec<(&Activity, bool, f64)> = scope
            .activities
            .iter()
            .filter(|purchase| purchase.id != refund.id && scope.is_purchase(purchase))
            .filter_map(|purchase| {
                let is_linked = linked.contains(&purchase.id);
                if !is_linked {
                    if purchase.currency != refund.currency || purchase.activity_date > latest {
                        return None;
                    }
                    match &needle {
                        Some(needle) => {
                            let notes = purchase.notes.as_deref().unwrap_or("").to_lowercase();
                            if !notes.contains(needle.as_str()) {
                                return None;
                            }
                        }
                        None if purchase.activity_date < earliest => return None,
                        None => {}
                    }
                }
                Some((
                    purchase,
                    is_linked,
                    candidate_score(refund, purchase, &refund_words),
                ))
            })
            .collect();
        candidates.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| b.2.total_cmp(&a.2))
                .then_with(|| b.0.activity_date.cmp(&a.0.activity_date))
        });
        let limit = req
            .limit
            .unwrap_or(DEFAULT_CANDIDATE_LIMIT)
            .clamp(1, MAX_CANDIDATE_LIMIT);
        candidates.truncate(limit.max(linked.len()));

        let ids: Vec<String> = candidates.iter().map(|(a, ..)| a.id.clone()).collect();
        let assignments = self.assignments.list_for_activities(&ids).await?;
        let splits = self.splits.list_for_activities(&ids).await?;
        Ok(candidates
            .into_iter()
            .map(|(purchase, is_linked, _)| {
                let split_categories: HashSet<&str> = splits
                    .iter()
                    .filter(|s| s.activity_id == purchase.id && s.taxonomy_id == SPENDING_TAXONOMY)
                    .map(|s| s.category_id.as_str())
                    .collect();
                let category_id = if split_categories.is_empty() {
                    assignments
                        .iter()
                        .find(|a| {
                            a.activity_id == purchase.id && a.taxonomy_id == SPENDING_TAXONOMY
                        })
                        .map(|a| a.category_id.clone())
                } else {
                    None
                };
                RefundLinkCandidate {
                    line: line(purchase),
                    refunded_elsewhere: refunded_elsewhere
                        .get(&purchase.id)
                        .copied()
                        .unwrap_or(0.0),
                    linked: is_linked,
                    category_id,
                    split_count: split_categories.len(),
                }
            })
            .collect())
    }

    /// Links a refund to the purchases it pays back; it then takes their
    /// spending category and event. Replaces any earlier link.
    pub async fn link_refund(&self, refund_id: &str, original_ids: Vec<String>) -> Result<()> {
        let mut ids: Vec<String> = Vec::with_capacity(original_ids.len());
        for id in original_ids.into_iter().map(|id| id.trim().to_string()) {
            if !id.is_empty() && !ids.contains(&id) {
                ids.push(id);
            }
        }
        if ids.is_empty() {
            return Err(invalid(
                "Choose at least one purchase to link the refund to",
            ));
        }
        if ids.len() > MAX_REFUND_ORIGINALS {
            return Err(invalid(&format!(
                "A refund can be linked to at most {MAX_REFUND_ORIGINALS} purchases"
            )));
        }
        if ids.iter().any(|id| id == refund_id) {
            return Err(invalid("A refund cannot be linked to itself"));
        }
        self.ensure_activity_in_spending_scope(refund_id).await?;
        let context = self
            .refund_context()
            .await?
            .ok_or_else(|| invalid("Spending tracking is disabled"))?;
        let scope = context.scope();
        let by_id = scope.by_id();
        let refund = *by_id
            .get(refund_id)
            .ok_or(SpendingError::ActivityNotFound)?;
        if !scope.is_refund(refund) {
            return Err(not_a_refund());
        }
        for id in &ids {
            let purchase = *by_id.get(id.as_str()).ok_or_else(|| {
                invalid("A linked purchase must be a transaction on a Spending account")
            })?;
            if !scope.is_purchase(purchase) {
                return Err(invalid(
                    "A refund can only be linked to purchases (money spent from a Spending account)",
                ));
            }
            if purchase.currency != refund.currency {
                return Err(invalid(
                    "A refund can only be linked to purchases in its own currency",
                ));
            }
        }
        self.refund_link_repo
            .set_refund_originals(refund_id, ids)
            .await
    }

    /// Unlinks a refund. It keeps the category and event it last took from
    /// its purchases, as its own.
    pub async fn unlink_refund(&self, refund_id: &str) -> Result<()> {
        self.ensure_activity_in_spending_scope(refund_id).await?;
        self.refund_link_repo
            .set_refund_originals(refund_id, Vec::new())
            .await
    }

    /// A linked refund's category, split lines and event come from its
    /// purchases; it cannot be given its own while linked.
    pub(super) fn ensure_not_linked_refund(&self, activity: &Activity) -> Result<()> {
        if self.is_linked_refund(activity) {
            return Err(invalid(
                "This refund takes its category and event from the purchase it pays back. Unlink it to change them.",
            ));
        }
        Ok(())
    }

    /// Whether the activity names a purchase that still exists.
    pub(super) fn is_linked_refund(&self, activity: &Activity) -> bool {
        refund_original_ids(activity)
            .iter()
            .any(|id| self.activity_repo.get_activity(id).is_ok())
    }
}

fn invalid(message: &str) -> anyhow::Error {
    SpendingError::InvalidInput {
        message: message.to_string(),
    }
    .into()
}

fn not_a_refund() -> anyhow::Error {
    invalid("Only a refund (a credit that reduces spending) can be linked to purchases")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merchant_words_drop_bank_noise_and_numbers() {
        let words = merchant_words(Some("CB AMAZON MKTP 12/03 Remboursement 4521"));
        assert_eq!(
            words,
            ["amazon", "mktp"].into_iter().map(String::from).collect()
        );
        assert!(merchant_words(None).is_empty());
    }
}
