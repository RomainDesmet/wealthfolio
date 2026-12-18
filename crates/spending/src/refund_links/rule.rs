//! What makes a refund linked: the one rule the storage refresh, the service
//! checks, the lists and the categorisation rules all read.
//!
//! A link holds while the activity is a refund (money back that reduces
//! spending, on a cash or card account) and at least one of the ids under its
//! `refund_of` names a purchase (money spent from a cash or card account) in
//! the refund's currency. Whether the accounts are tracked in Spending does
//! not enter into it: untracking an account hides its rows, it does not undo
//! what was linked on them.
//!
//! A refund is never a purchase, so a link never chains: an activity that
//! stops being a refund loses its link at the next refresh, and an activity
//! that stops being a purchase leaves the refunds that named it.

use wealthfolio_core::activities::Activity;

use super::model::refund_original_ids;
use crate::activity_classification::{classify_activity, SpendingClassification};

/// Whether `activity`, on an account of `account_type`, is a refund.
///
/// The plain classifier is enough: the aggregation one only differs on linked
/// transfers, which are neither refunds nor purchases either way.
pub fn is_refund(activity: &Activity, account_type: &str) -> bool {
    classify_activity(activity, account_type) == SpendingClassification::ExpenseRefund
}

/// Whether `activity`, on an account of `account_type`, is a purchase.
pub fn is_purchase(activity: &Activity, account_type: &str) -> bool {
    classify_activity(activity, account_type) == SpendingClassification::Expense
}

/// The purchases `refund` is linked to, in the order it names them: the ids
/// under its `refund_of` that name, among `purchases` (each with its account
/// type), a purchase in the refund's currency. Empty when `refund` is not a
/// refund. Rows of `purchases` it does not name are ignored.
pub fn linked_purchase_ids(
    refund: &Activity,
    refund_account_type: &str,
    purchases: &[(&Activity, &str)],
) -> Vec<String> {
    if !is_refund(refund, refund_account_type) {
        return Vec::new();
    }
    refund_original_ids(refund)
        .into_iter()
        .filter(|id| *id != refund.id)
        .filter(|id| {
            purchases.iter().any(|(purchase, account_type)| {
                purchase.id == *id
                    && purchase.currency == refund.currency
                    && is_purchase(purchase, account_type)
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use wealthfolio_core::accounts::account_types;

    fn activity(
        id: &str,
        activity_type: &str,
        subtype: Option<&str>,
        refund_of: &[&str],
    ) -> Activity {
        serde_json::from_value(json!({
            "id": id,
            "accountId": "account",
            "activityType": activity_type,
            "subtype": subtype,
            "status": "POSTED",
            "activityDate": "2026-01-01T00:00:00Z",
            "amount": "10",
            "currency": "EUR",
            "isUserModified": false,
            "needsReview": false,
            "createdAt": "2026-01-01T00:00:00Z",
            "updatedAt": "2026-01-01T00:00:00Z",
            "metadata": (!refund_of.is_empty()).then(|| json!({ "refund_of": refund_of })),
        }))
        .expect("activity")
    }

    #[test]
    fn a_refund_is_linked_to_the_purchases_it_names() {
        let refund = activity("r", "CREDIT", Some("REFUND"), &["p", "q", "gone"]);
        let p = activity("p", "WITHDRAWAL", None, &[]);
        let q = activity("q", "WITHDRAWAL", None, &[]);
        let ids = linked_purchase_ids(
            &refund,
            account_types::CASH,
            &[(&q, account_types::CASH), (&p, account_types::CREDIT_CARD)],
        );
        assert_eq!(ids, vec!["p".to_string(), "q".to_string()]);
    }

    #[test]
    fn what_is_no_longer_a_refund_is_linked_to_nothing() {
        // A refund edited into a bonus (income) keeps `refund_of` until the
        // next refresh; it is not linked meanwhile.
        let bonus = activity("r", "CREDIT", Some("BONUS"), &["p"]);
        let p = activity("p", "WITHDRAWAL", None, &[]);
        assert!(
            linked_purchase_ids(&bonus, account_types::CASH, &[(&p, account_types::CASH)])
                .is_empty()
        );
    }

    #[test]
    fn what_is_no_longer_a_purchase_leaves_the_link() {
        let refund = activity(
            "r",
            "CREDIT",
            Some("REFUND"),
            &["deposit", "transfer", "euro", "other"],
        );
        let deposit = activity("deposit", "DEPOSIT", None, &[]);
        let transfer = Activity {
            source_group_id: Some("pair".into()),
            ..activity("transfer", "TRANSFER_OUT", None, &[])
        };
        let euro = Activity {
            currency: "USD".into(),
            ..activity("euro", "WITHDRAWAL", None, &[])
        };
        let other = activity("other", "WITHDRAWAL", None, &[]);
        let ids = linked_purchase_ids(
            &refund,
            account_types::CASH,
            &[
                (&deposit, account_types::CASH),
                (&transfer, account_types::CASH),
                (&euro, account_types::CASH),
                (&other, account_types::SECURITIES),
            ],
        );
        assert!(ids.is_empty(), "{ids:?}");
    }

    #[test]
    fn a_refund_never_counts_as_a_purchase_so_links_do_not_chain() {
        let first = activity("first", "CREDIT", Some("REFUND"), &["p"]);
        let second = activity("second", "CREDIT", Some("REFUND"), &["first"]);
        assert!(!is_purchase(&first, account_types::CASH));
        assert!(linked_purchase_ids(
            &second,
            account_types::CASH,
            &[(&first, account_types::CASH)]
        )
        .is_empty());
    }
}
