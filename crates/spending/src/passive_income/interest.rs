//! Where the interest to come is read from. The forecast hands over the interest received
//! (dated, in the base currency) and gets back the payments to come: only this module knows
//! that today they come from the Treasury tab's recurring operations. Another detector of
//! recurring payments takes its place by implementing [`InterestSchedule`].

use std::collections::BTreeSet;

use chrono::NaiveDate;
use wealthfolio_core::activities::Activity;

use super::forecast::interest_payments;
use super::model::PassiveIncomePayment;
use crate::treasury::recurring;
use crate::treasury::service::cash_movement;

/// An interest payment received, in the base currency.
pub(crate) struct ReceivedInterest<'a> {
    pub activity: &'a Activity,
    pub day: NaiveDate,
    pub amount: f64,
}

/// The interest expected from `today` (excluded) to `until`, from the interest received.
pub(crate) trait InterestSchedule {
    fn coming(
        &self,
        received: &[ReceivedInterest<'_>],
        today: NaiveDate,
        until: NaiveDate,
        base_currency: &str,
        account_name: &dyn Fn(&str) -> String,
    ) -> Vec<PassiveIncomePayment>;
}

/// The Treasury tab's rhythms: the same detector and the same dismissed recurrences, so a
/// rhythm the user dismissed there is not projected here either.
pub(crate) struct TreasuryRhythms {
    pub dismissed: BTreeSet<String>,
}

impl InterestSchedule for TreasuryRhythms {
    fn coming(
        &self,
        received: &[ReceivedInterest<'_>],
        today: NaiveDate,
        until: NaiveDate,
        base_currency: &str,
        account_name: &dyn Fn(&str) -> String,
    ) -> Vec<PassiveIncomePayment> {
        let movements: Vec<recurring::Movement> = received
            .iter()
            .map(|r| cash_movement(r.activity, r.day, r.amount))
            .collect();
        interest_payments(
            &recurring::detect(&movements, today),
            &self.dismissed,
            until,
            base_currency,
            account_name,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use wealthfolio_core::activities::ActivityStatus;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn interest(notes: Option<&str>) -> Activity {
        Activity {
            id: "a".to_string(),
            account_id: "savings".to_string(),
            asset_id: None,
            activity_type: "INTEREST".to_string(),
            activity_type_override: None,
            source_type: None,
            subtype: None,
            status: ActivityStatus::Posted,
            activity_date: Utc::now(),
            settlement_date: None,
            quantity: None,
            unit_price: None,
            amount: None,
            fee: None,
            tax: None,
            currency: "EUR".to_string(),
            fx_rate: None,
            notes: notes.map(str::to_string),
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

    #[test]
    fn yearly_interest_received_is_expected_again_unless_dismissed() {
        let unlabelled = interest(None);
        let received = [
            ReceivedInterest {
                activity: &unlabelled,
                day: date(2024, 12, 31),
                amount: 80.0,
            },
            ReceivedInterest {
                activity: &unlabelled,
                day: date(2025, 12, 31),
                amount: 120.0,
            },
        ];
        let name = |id: &str| format!("Account {id}");
        let mut rhythms = TreasuryRhythms {
            dismissed: BTreeSet::new(),
        };
        let coming = rhythms.coming(
            &received,
            date(2026, 12, 19),
            date(2027, 11, 30),
            "EUR",
            &name,
        );
        assert_eq!(coming.len(), 1);
        assert_eq!(coming[0].date, "2026-12-31");
        assert_eq!(coming[0].account_name, "Account savings");
        assert_eq!(coming[0].label, "INTEREST");
        assert_eq!(
            (coming[0].past_min, coming[0].past_max),
            (Some(80.0), Some(120.0))
        );

        rhythms.dismissed = coming
            .iter()
            .filter_map(|p| p.recurrence_id.clone())
            .collect();
        assert!(rhythms
            .coming(
                &received,
                date(2026, 12, 19),
                date(2027, 11, 30),
                "EUR",
                &name
            )
            .is_empty());
    }
}
