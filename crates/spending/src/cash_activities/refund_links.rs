//! Refund ↔ purchase links on the Spending accounts: listing them, finding
//! the purchases a refund could pay back, linking and unlinking.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use chrono::Duration;
use rust_decimal::Decimal;
use wealthfolio_core::accounts::AccountRepositoryTrait;
use wealthfolio_core::activities::{Activity, ActivityRepositoryTrait};

use super::{CashActivityService, TargetAccounts, SPENDING_TAXONOMY};
use crate::activity_classification::{activity_abs_amount, decimal_to_f64};
use crate::error::SpendingError;
use crate::payees::bank_text;
use crate::refund_links::{
    allocate_proportionally, is_purchase, is_refund, linked_purchase_ids, refund_original_ids,
    RefundLink, RefundLinkCandidate, RefundLinkCandidatesRequest, RefundLinkLine,
    RefundLinkOriginal, MAX_REFUND_ORIGINALS,
};

const DEFAULT_CANDIDATE_LIMIT: usize = 40;
const MAX_CANDIDATE_LIMIT: usize = 200;
/// Without a search, purchases from the year before the refund are offered.
const CANDIDATE_WINDOW_DAYS: i64 = 365;

/// Every activity on the Spending accounts, the purchases their refunds name
/// elsewhere, and the type of every account they sit on.
pub(super) struct RefundContext {
    activities: Vec<Activity>,
    outside: Vec<Activity>,
    account_types: HashMap<String, String>,
}

impl RefundContext {
    fn scope(&self) -> RefundScope<'_> {
        RefundScope::new(&self.activities, &self.outside, &self.account_types)
    }
}

/// The purchases the refunds among `activities` name that are not in it
/// (on an untracked or archived account), with the types of their accounts.
/// Links hold there too; only the lists leave those rows out.
pub(super) fn purchases_outside(
    activities: &[Activity],
    activity_repo: &dyn ActivityRepositoryTrait,
    account_repo: &dyn AccountRepositoryTrait,
) -> Result<(Vec<Activity>, HashMap<String, String>)> {
    let present: HashSet<&str> = activities.iter().map(|a| a.id.as_str()).collect();
    let mut missing: Vec<String> = Vec::new();
    for id in activities.iter().flat_map(refund_original_ids) {
        if !present.contains(id.as_str()) && !missing.contains(&id) {
            missing.push(id);
        }
    }
    let outside: Vec<Activity> = missing
        .iter()
        .filter_map(|id| activity_repo.get_activity(id).ok())
        .collect();
    let account_ids: Vec<String> = outside
        .iter()
        .map(|a| a.account_id.clone())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let types = if account_ids.is_empty() {
        HashMap::new()
    } else {
        account_repo
            .list(None, None, Some(&account_ids))
            .map_err(|e| anyhow::anyhow!(e.to_string()))?
            .into_iter()
            .map(|account| (account.id, account.account_type))
            .collect()
    };
    Ok((outside, types))
}

/// Activities of the Spending accounts read as refunds and purchases, by the
/// shared rule (`crate::refund_links::linked_purchase_ids`).
pub(super) struct RefundScope<'a> {
    activities: &'a [Activity],
    outside: &'a [Activity],
    account_types: &'a HashMap<String, String>,
}

impl<'a> RefundScope<'a> {
    /// `account_types` covers the accounts of `activities` and `outside`.
    pub(super) fn new(
        activities: &'a [Activity],
        outside: &'a [Activity],
        account_types: &'a HashMap<String, String>,
    ) -> Self {
        Self {
            activities,
            outside,
            account_types,
        }
    }

    fn account_type(&self, activity: &Activity) -> Option<&'a str> {
        self.account_types
            .get(&activity.account_id)
            .map(String::as_str)
    }

    fn is_refund(&self, activity: &Activity) -> bool {
        self.account_type(activity)
            .is_some_and(|kind| is_refund(activity, kind))
    }

    fn is_purchase(&self, activity: &Activity) -> bool {
        self.account_type(activity)
            .is_some_and(|kind| is_purchase(activity, kind))
    }

    /// Every activity of the scope, the Spending accounts' first.
    fn by_id(&self) -> HashMap<&'a str, &'a Activity> {
        let mut by_id: HashMap<&'a str, &'a Activity> =
            self.outside.iter().map(|a| (a.id.as_str(), a)).collect();
        by_id.extend(self.activities.iter().map(|a| (a.id.as_str(), a)));
        by_id
    }

    fn in_spending(&self, id: &str) -> bool {
        self.activities.iter().any(|a| a.id == id)
    }

    /// The link of a refund on the Spending accounts, with the part of it
    /// each purchase gets; `None` when it is not linked.
    fn link(
        &self,
        refund: &'a Activity,
        by_id: &HashMap<&'a str, &'a Activity>,
    ) -> Option<RefundLink> {
        let refund_type = self.account_type(refund)?;
        let named: Vec<(&Activity, &str)> = refund_original_ids(refund)
            .iter()
            .filter_map(|id| by_id.get(id.as_str()).copied())
            .filter_map(|purchase| self.account_type(purchase).map(|kind| (purchase, kind)))
            .collect();
        let originals: Vec<&Activity> = linked_purchase_ids(refund, refund_type, &named)
            .iter()
            .filter_map(|id| by_id.get(id.as_str()).copied())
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
                    refunded: decimal_to_f64(parts.get(&index).copied().unwrap_or(Decimal::ZERO)),
                })
                .collect(),
        })
    }

    /// The links of the refunds on the Spending accounts. Their purchases can
    /// sit outside them.
    pub(super) fn links(&self) -> Vec<RefundLink> {
        let by_id = self.by_id();
        self.activities
            .iter()
            .filter_map(|refund| self.link(refund, &by_id))
            .collect()
    }
}

/// A linked refund a search result folds into its purchases: the refund and
/// every purchase it pays back are in the result, so hiding the refund and
/// taking it off them leaves the result's rows adding up to the same net.
/// A refund with a purchase outside the result (another period, account or
/// category) is not folded: it stays listed, its purchase stays whole.
pub(super) struct FoldedRefund {
    pub(super) refund_id: String,
    /// Its purchases, weighted by their amounts as the links share it.
    purchases: Vec<(String, Decimal)>,
}

impl FoldedRefund {
    /// The refund's signed `net` (and its converted `net_base`) shared across
    /// its purchases in proportion; the parts add up to `net` (and
    /// `net_base`) exactly.
    pub(super) fn parts(
        &self,
        net: Decimal,
        net_base: Option<Decimal>,
    ) -> Vec<(String, Decimal, Option<Decimal>)> {
        let shares = allocate_proportionally(net.abs(), &self.purchases);
        let sign = if net < Decimal::ZERO {
            Decimal::NEGATIVE_ONE
        } else {
            Decimal::ONE
        };
        let mut base_left = net_base;
        let last = shares.len().saturating_sub(1);
        shares
            .into_iter()
            .enumerate()
            .map(|(index, (id, share))| {
                let part_base = if index == last {
                    base_left
                } else {
                    let part = net_base.map(|base| base * share / net.abs());
                    base_left = base_left.zip(part).map(|(left, part)| left - part);
                    part
                };
                (id, sign * share, part_base)
            })
            .collect()
    }
}

/// The links of `links` that `result` folds (see `FoldedRefund`).
pub(super) fn fold_linked_refunds(result: &[Activity], links: &[RefundLink]) -> Vec<FoldedRefund> {
    let by_id: HashMap<&str, &Activity> = result.iter().map(|a| (a.id.as_str(), a)).collect();
    links
        .iter()
        .filter(|link| by_id.contains_key(link.refund.id.as_str()))
        .filter_map(|link| {
            let purchases: Option<Vec<(String, Decimal)>> = link
                .originals
                .iter()
                .map(|original| {
                    by_id
                        .get(original.line.id.as_str())
                        .map(|purchase| (purchase.id.clone(), activity_abs_amount(purchase)))
                })
                .collect();
            Some(FoldedRefund {
                refund_id: link.refund.id.clone(),
                purchases: purchases?,
            })
        })
        .collect()
}

fn line(activity: &Activity) -> RefundLinkLine {
    RefundLinkLine {
        id: activity.id.clone(),
        account_id: activity.account_id.clone(),
        activity_date: activity.activity_date,
        label: bank_label(activity).map(str::to_string),
        amount: decimal_to_f64(activity_abs_amount(activity)),
        currency: activity.currency.clone(),
    }
}

/// The bank's text for an activity: its description, else its note (the
/// text imports wrote before descriptions existed), as payees read it.
pub(crate) fn bank_label(activity: &Activity) -> Option<&str> {
    bank_text(
        None,
        activity.description.as_deref(),
        activity.notes.as_deref(),
    )
}

/// Words of a label that can name a merchant: three letters or more, not a
/// number, not one of the words banks put on every line.
pub(crate) fn merchant_words(label: Option<&str>) -> HashSet<String> {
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
    label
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
    let words = merchant_words(bank_label(purchase));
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
            types: mut account_types,
            ..
        } = self.resolve_target_accounts(None, &s.account_ids)?;
        if ids.is_empty() {
            return Ok(None);
        }
        let activities = self
            .activity_repo
            .get_activities_by_account_ids(&ids)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        let (outside, outside_types) = purchases_outside(
            &activities,
            self.activity_repo.as_ref(),
            self.account_repo.as_ref(),
        )?;
        account_types.extend(outside_types);
        Ok(Some(RefundContext {
            activities,
            outside,
            account_types,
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
        let refund_words = merchant_words(bank_label(refund));
        let mut candidates: Vec<(&Activity, bool, f64)> = scope
            .activities
            .iter()
            .chain(
                scope
                    .outside
                    .iter()
                    .filter(|purchase| linked.contains(&purchase.id)),
            )
            .filter(|purchase| purchase.id != refund.id && scope.is_purchase(purchase))
            .filter_map(|purchase| {
                let is_linked = linked.contains(&purchase.id);
                if !is_linked {
                    if purchase.currency != refund.currency || purchase.activity_date > latest {
                        return None;
                    }
                    match &needle {
                        Some(needle) => {
                            // Searched like the Spending list: the description
                            // and the note.
                            let found = [&purchase.description, &purchase.notes]
                                .into_iter()
                                .flatten()
                                .any(|text| text.to_lowercase().contains(needle.as_str()));
                            if !found {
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
        // A purchase already linked stays choosable after its account left
        // Spending; a new one must be on a Spending account.
        let already: HashSet<String> = refund_original_ids(refund).into_iter().collect();
        for id in &ids {
            let purchase = by_id
                .get(id.as_str())
                .copied()
                .filter(|_| scope.in_spending(id) || already.contains(id))
                .ok_or_else(|| {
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
        if self.is_linked_refund(activity)? {
            return Err(invalid(
                "This refund takes its category and event from the purchase it pays back. Unlink it to change them.",
            ));
        }
        Ok(())
    }

    /// Whether the activity is a refund linked to a purchase, by the shared
    /// rule: it reads the same as the storage refresh and the lists.
    pub(super) fn is_linked_refund(&self, activity: &Activity) -> Result<bool> {
        let ids = refund_original_ids(activity);
        if ids.is_empty() {
            return Ok(false);
        }
        let purchases: Vec<Activity> = ids
            .iter()
            .filter_map(|id| self.activity_repo.get_activity(id).ok())
            .collect();
        let account_ids: Vec<String> = purchases
            .iter()
            .map(|a| a.account_id.clone())
            .chain(std::iter::once(activity.account_id.clone()))
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        let types: HashMap<String, String> = self
            .account_repo
            .list(None, None, Some(&account_ids))
            .map_err(|e| anyhow::anyhow!(e.to_string()))?
            .into_iter()
            .map(|account| (account.id, account.account_type))
            .collect();
        let Some(refund_type) = types.get(&activity.account_id) else {
            return Ok(false);
        };
        let purchases: Vec<(&Activity, &str)> = purchases
            .iter()
            .filter_map(|p| types.get(&p.account_id).map(|kind| (p, kind.as_str())))
            .collect();
        Ok(!linked_purchase_ids(activity, refund_type, &purchases).is_empty())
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

    fn with_texts(description: Option<&str>, notes: Option<&str>) -> Activity {
        let mut activity: Activity = serde_json::from_value(serde_json::json!({
            "id": "a",
            "accountId": "card",
            "activityType": "WITHDRAWAL",
            "status": "POSTED",
            "activityDate": "2026-03-01T00:00:00Z",
            "currency": "EUR",
            "isUserModified": false,
            "needsReview": false,
            "createdAt": "2026-03-01T00:00:00Z",
            "updatedAt": "2026-03-01T00:00:00Z",
        }))
        .expect("activity");
        activity.description = description.map(str::to_string);
        activity.notes = notes.map(str::to_string);
        activity
    }

    #[test]
    fn the_bank_label_is_the_description_else_the_note() {
        // An import since 3.14 keeps the bank's text in the description; the
        // note is the user's.
        let imported = with_texts(Some("CB AMAZON MKTP"), Some("gift for Paul"));
        assert_eq!(bank_label(&imported), Some("CB AMAZON MKTP"));
        assert_eq!(
            merchant_words(bank_label(&imported)),
            ["amazon", "mktp"].into_iter().map(String::from).collect()
        );
        // Older rows and manual ones have only a note.
        assert_eq!(
            bank_label(&with_texts(None, Some("CB FNAC"))),
            Some("CB FNAC")
        );
        assert_eq!(
            bank_label(&with_texts(Some("  "), Some("CB FNAC"))),
            Some("CB FNAC")
        );
        assert_eq!(bank_label(&with_texts(None, None)), None);
    }
}
