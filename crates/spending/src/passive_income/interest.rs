//! Where the interest to come is read from. The forecast hands over the interest received
//! (dated, in the base currency) and gets back the payments to come: only this module knows
//! that today they come from the Treasury tab's recurring operations. Another detector of
//! recurring payments takes its place by implementing [`InterestSchedule`].

use std::collections::BTreeSet;

use chrono::NaiveDate;
use wealthfolio_core::activities::Activity;

use super::model::{PassiveIncomePayment, PassiveIncomeSource, PaymentCadence, PaymentStatus};
use crate::treasury::recurring::{running_rhythms, Movement, Recurrence};
use crate::treasury::service::cash_movement;
use crate::treasury::RecurrenceCadence;

/// An interest payment, received or recorded with a date to come, in the base currency.
pub(crate) struct ReceivedInterest<'a> {
    pub activity: &'a Activity,
    pub day: NaiveDate,
    pub amount: f64,
}

/// The interest to come.
pub(crate) struct ComingInterest {
    /// The payments expected in `(today, until]`, estimated.
    pub estimates: Vec<PassiveIncomePayment>,
    /// For each payment recorded with a date to come, in the order given, the rhythm it is
    /// an occurrence of: it stands in for that rhythm's estimate, and only that one.
    pub recorded_rhythms: Vec<Option<String>>,
}

/// The interest expected from `today` (excluded) to `until`, from the interest received.
pub(crate) trait InterestSchedule {
    fn coming(
        &self,
        received: &[ReceivedInterest<'_>],
        recorded: &[ReceivedInterest<'_>],
        today: NaiveDate,
        until: NaiveDate,
        base_currency: &str,
        account_name: &dyn Fn(&str) -> String,
    ) -> ComingInterest;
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
        recorded: &[ReceivedInterest<'_>],
        today: NaiveDate,
        until: NaiveDate,
        base_currency: &str,
        account_name: &dyn Fn(&str) -> String,
    ) -> ComingInterest {
        let movement = |r: &ReceivedInterest<'_>| cash_movement(r.activity, r.day, r.amount);
        let movements: Vec<Movement> = received.iter().map(movement).collect();
        let recurrences = running_rhythms(&movements, today);
        ComingInterest {
            estimates: interest_payments(
                &recurrences,
                &movements,
                &self.dismissed,
                until,
                base_currency,
                account_name,
            ),
            recorded_rhythms: recorded
                .iter()
                .map(|r| {
                    let coming = movement(r);
                    recurrences
                        .iter()
                        .find(|recurrence| recurrence.matches(&coming))
                        .map(|recurrence| recurrence.id.clone())
                })
                .collect(),
        }
    }
}

fn cadence(recurrence: RecurrenceCadence) -> PaymentCadence {
    match recurrence {
        RecurrenceCadence::Weekly => PaymentCadence::Weekly,
        RecurrenceCadence::Monthly => PaymentCadence::Monthly,
        RecurrenceCadence::Quarterly => PaymentCadence::Quarterly,
        RecurrenceCadence::SemiAnnual => PaymentCadence::SemiAnnual,
        RecurrenceCadence::Yearly => PaymentCadence::Yearly,
    }
}

/// The interest the running recurring inflows among `movements` (the interest received)
/// lead to, paid in `(today, until]`, those the user dismissed left out. A weekly or
/// monthly one is expected at its usual (median) amount; a rarer one at its latest, its
/// past payments having followed older balances and rates. `account_name` names an account.
fn interest_payments(
    recurrences: &[Recurrence],
    movements: &[Movement],
    dismissed: &BTreeSet<String>,
    until: NaiveDate,
    base_currency: &str,
    account_name: &dyn Fn(&str) -> String,
) -> Vec<PassiveIncomePayment> {
    let mut payments = Vec::new();
    for r in recurrences {
        if r.amount <= 0.0 || dismissed.contains(&r.id) {
            continue;
        }
        let past: Vec<&Movement> = movements.iter().filter(|m| r.matches(m)).collect();
        let Some(last) = past.iter().max_by_key(|m| m.day) else {
            continue;
        };
        let amounts = past.iter().map(|m| m.amount);
        let past_min = amounts.clone().fold(f64::INFINITY, f64::min);
        let past_max = amounts.fold(f64::NEG_INFINITY, f64::max);
        let from_last = !matches!(
            r.cadence,
            RecurrenceCadence::Weekly | RecurrenceCadence::Monthly
        );
        let amount = if from_last { last.amount } else { r.amount };
        let name = account_name(&r.account_id);
        for day in r.schedule(until) {
            payments.push(PassiveIncomePayment {
                date: day.to_string(),
                date_is_payment: true,
                source: PassiveIncomeSource::Interest,
                status: PaymentStatus::Estimated,
                amount_is_known: false,
                cadence: Some(cadence(r.cadence)),
                account_id: r.account_id.clone(),
                account_name: name.clone(),
                asset_id: None,
                symbol: None,
                label: r.label.clone(),
                amount,
                native_amount: amount,
                native_currency: base_currency.to_string(),
                ex_date: None,
                amount_per_share: None,
                quantity: None,
                past_min: Some(past_min),
                past_max: Some(past_max),
                past_payments: past.len() as u32,
                amount_from_last: from_last,
                recurrence_id: Some(r.id.clone()),
            });
        }
    }
    payments
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::passive_income::forecast::{assemble, horizon_end};
    use chrono::Utc;
    use wealthfolio_core::activities::ActivityStatus;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn interest(account: &str, day: NaiveDate, amount: f64, label: &str) -> Movement {
        Movement {
            account_id: account.into(),
            day,
            amount,
            label: label.into(),
            own_transfer: false,
            interest: true,
            payee_id: None,
        }
    }

    fn payments(movements: &[Movement], today: NaiveDate) -> Vec<PassiveIncomePayment> {
        interest_payments(
            &running_rhythms(movements, today),
            movements,
            &BTreeSet::new(),
            horizon_end(today),
            "EUR",
            &|id: &str| id.to_uppercase(),
        )
    }

    #[test]
    fn yearly_interest_across_the_new_year_is_expected_at_its_latest_amount() {
        let today = date(2026, 12, 19);
        // One passbook paid on the last days of December, another on 2 January.
        let movements = vec![
            interest("passbook", date(2024, 12, 31), 300.0, "INTERETS 2024"),
            interest("passbook", date(2025, 12, 31), 240.0, "INTERETS 2025"),
            interest("savings", date(2025, 1, 2), 80.0, "INTERETS 2024"),
            interest("savings", date(2026, 1, 2), 60.0, "INTERETS 2025"),
        ];
        let forecast = assemble(payments(&movements, today), today, "EUR");
        assert_eq!(forecast.months.len(), 12);
        assert_eq!(forecast.months[0].month, "2026-12");
        // The latest payments, 240 and 60: not the medians, 270 and 70.
        assert_eq!(forecast.months[0].interest_estimated, 240.0);
        assert_eq!(forecast.months[1].interest_estimated, 60.0);
        assert_eq!(forecast.total, 300.0);
        let first = &forecast.payments[0];
        assert_eq!(first.date, "2026-12-31");
        assert_eq!(first.account_name, "PASSBOOK");
        assert!(first.amount_from_last);
        assert_eq!(
            (first.past_min, first.past_max, first.past_payments),
            (Some(240.0), Some(300.0), 2)
        );
        assert_eq!(forecast.payments[1].date, "2027-01-02");
        // The next ones, on 31 December 2027 and 2 January 2028, are past the horizon.
        assert_eq!(forecast.payments.len(), 2);
    }

    #[test]
    fn a_closed_passbook_is_no_longer_expected() {
        // Paid twice, then closed: nothing since last winter but one.
        let movements = vec![
            interest("closed", date(2023, 12, 31), 50.0, "INTERETS"),
            interest("closed", date(2024, 12, 31), 55.0, "INTERETS"),
        ];
        assert!(payments(&movements, date(2026, 12, 19)).is_empty());
    }

    #[test]
    fn monthly_interest_fills_every_month_at_its_usual_amount() {
        let today = date(2026, 12, 19);
        let mut movements: Vec<Movement> = (1..=10)
            .map(|month| interest("savings", date(2026, month, 28), 4.0, "INTERETS"))
            .collect();
        movements.push(interest("savings", date(2026, 11, 28), 9.0, "INTERETS"));
        let found = payments(&movements, today);
        let forecast = assemble(found.clone(), today, "EUR");
        assert!(forecast.months.iter().all(|m| m.interest_estimated == 4.0));
        assert_eq!(forecast.total, 48.0);
        assert_eq!(found[0].cadence, Some(PaymentCadence::Monthly));
        assert!(!found[0].amount_from_last);
        assert_eq!(
            (found[0].past_min, found[0].past_max),
            (Some(4.0), Some(9.0))
        );

        // A recurring outflow is no income.
        let fees: Vec<Movement> = movements
            .iter()
            .map(|m| Movement {
                amount: -m.amount,
                ..m.clone()
            })
            .collect();
        assert!(payments(&fees, today).is_empty());
    }

    fn activity(notes: Option<&str>) -> Activity {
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

    #[test]
    fn yearly_interest_received_is_expected_again_unless_dismissed() {
        let unlabelled = activity(None);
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
        let coming = rhythms
            .coming(
                &received,
                &[],
                date(2026, 12, 19),
                date(2027, 11, 30),
                "EUR",
                &name,
            )
            .estimates;
        assert_eq!(coming.len(), 1);
        assert_eq!(coming[0].date, "2026-12-31");
        assert_eq!(coming[0].account_name, "Account savings");
        // No type code for a label: the screens name it.
        assert_eq!(coming[0].label, "");
        assert_eq!(coming[0].amount, 120.0);

        rhythms.dismissed = coming
            .iter()
            .filter_map(|p| p.recurrence_id.clone())
            .collect();
        assert!(rhythms
            .coming(
                &received,
                &[],
                date(2026, 12, 19),
                date(2027, 11, 30),
                "EUR",
                &name
            )
            .estimates
            .is_empty());
    }

    #[test]
    fn a_recorded_payment_is_tied_to_its_own_rhythm() {
        let monthly = activity(Some("INTERETS MENSUELS"));
        let yearly = activity(Some("PRIME ANNUELLE"));
        let other = activity(Some("REGULARISATION"));
        let mut received: Vec<ReceivedInterest> = (1..=11)
            .map(|month| ReceivedInterest {
                activity: &monthly,
                day: date(2026, month, 28),
                amount: 3.0,
            })
            .collect();
        for year in [2024, 2025] {
            received.push(ReceivedInterest {
                activity: &yearly,
                day: date(year, 12, 31),
                amount: 40.0,
            });
        }
        let recorded = [
            ReceivedInterest {
                activity: &monthly,
                day: date(2026, 12, 28),
                amount: 3.0,
            },
            ReceivedInterest {
                activity: &other,
                day: date(2026, 12, 30),
                amount: 5.0,
            },
        ];
        let schedule = TreasuryRhythms {
            dismissed: BTreeSet::new(),
        };
        let coming = schedule.coming(
            &received,
            &recorded,
            date(2026, 12, 19),
            date(2027, 11, 30),
            "EUR",
            &|id: &str| id.to_string(),
        );
        let monthly_id = coming
            .estimates
            .iter()
            .find(|p| p.cadence == Some(PaymentCadence::Monthly))
            .and_then(|p| p.recurrence_id.clone());
        assert!(monthly_id.is_some());
        assert_eq!(coming.recorded_rhythms, vec![monthly_id, None]);
    }
}
