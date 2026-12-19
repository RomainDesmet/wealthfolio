//! The twelve months ahead: the coming interest read from the Treasury tab's recurring
//! operations, and the payments gathered month by month.

use std::collections::BTreeSet;

use chrono::{Datelike, Duration, NaiveDate};

use super::model::{
    PassiveIncomeForecast, PassiveIncomeMonth, PassiveIncomePayment, PassiveIncomeSource,
    PaymentCadence, PaymentStatus,
};
use crate::treasury::recurring::Recurrence;
use crate::treasury::RecurrenceCadence;

/// How many calendar months the forecast covers, the current one included.
pub(crate) const FORECAST_MONTHS: i32 = 12;

fn first_of_month(day: NaiveDate) -> NaiveDate {
    day.with_day(1).unwrap_or(day)
}

fn add_months(first_of_month: NaiveDate, months: i32) -> NaiveDate {
    let index = first_of_month.year() * 12 + first_of_month.month0() as i32 + months;
    NaiveDate::from_ymd_opt(index.div_euclid(12), index.rem_euclid(12) as u32 + 1, 1)
        .unwrap_or(first_of_month)
}

/// The last day the forecast covers: the end of the twelfth month, the current one first.
pub(crate) fn horizon_end(today: NaiveDate) -> NaiveDate {
    add_months(first_of_month(today), FORECAST_MONTHS) - Duration::days(1)
}

fn cadence(recurrence: RecurrenceCadence) -> PaymentCadence {
    match recurrence {
        RecurrenceCadence::Weekly => PaymentCadence::Weekly,
        RecurrenceCadence::Monthly => PaymentCadence::Monthly,
        RecurrenceCadence::Yearly => PaymentCadence::Yearly,
    }
}

/// The days of a period, to tell a confirmed payment from the estimate it replaces.
pub(crate) fn cadence_days(cadence: Option<PaymentCadence>) -> i64 {
    match cadence {
        Some(PaymentCadence::Weekly) => 7,
        Some(PaymentCadence::Monthly) | None => 30,
        Some(PaymentCadence::Quarterly) => 91,
        Some(PaymentCadence::SemiAnnual) => 182,
        Some(PaymentCadence::Yearly) => 365,
    }
}

/// The interest the recurring inflows found among interest movements lead to, paid in
/// `(today, until]`: the Treasury tab's own rhythms, at their usual amount, those the user
/// dismissed there left out. `account_name` names an account.
pub(crate) fn interest_payments(
    recurrences: &[Recurrence],
    dismissed: &BTreeSet<String>,
    until: NaiveDate,
    base_currency: &str,
    account_name: impl Fn(&str) -> String,
) -> Vec<PassiveIncomePayment> {
    recurrences
        .iter()
        .filter(|r| r.amount > 0.0 && !dismissed.contains(&r.id))
        .flat_map(|r| {
            let name = account_name(&r.account_id);
            r.schedule(until)
                .into_iter()
                .map(move |day| PassiveIncomePayment {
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
                    amount: r.amount,
                    native_amount: r.amount,
                    native_currency: base_currency.to_string(),
                    ex_date: None,
                    amount_per_share: None,
                    quantity: None,
                    past_min: Some(r.min_amount),
                    past_max: Some(r.max_amount),
                    past_payments: r.occurrences as u32,
                    recurrence_id: Some(r.id.clone()),
                })
        })
        .collect()
}

/// Leaves out the estimates a confirmed payment of the same account, source and holding
/// stands in for: those within half a period of it.
pub(crate) fn drop_replaced_estimates(payments: &mut Vec<PassiveIncomePayment>) {
    let confirmed: Vec<(String, PassiveIncomeSource, Option<String>, NaiveDate)> = payments
        .iter()
        .filter(|p| p.status == PaymentStatus::Confirmed)
        .filter_map(|p| {
            let day = NaiveDate::parse_from_str(&p.date, "%Y-%m-%d").ok()?;
            Some((p.account_id.clone(), p.source, p.asset_id.clone(), day))
        })
        .collect();
    payments.retain(|p| {
        if p.status == PaymentStatus::Confirmed {
            return true;
        }
        let Ok(day) = NaiveDate::parse_from_str(&p.date, "%Y-%m-%d") else {
            return true;
        };
        let half = cadence_days(p.cadence) / 2;
        !confirmed
            .iter()
            .any(|(account, source, asset, confirmed_day)| {
                *account == p.account_id
                    && *source == p.source
                    && *asset == p.asset_id
                    && (day - *confirmed_day).num_days().abs() <= half
            })
    });
}

/// The forecast of `payments` (any order) from `today`: month by month and in total.
pub(crate) fn assemble(
    mut payments: Vec<PassiveIncomePayment>,
    today: NaiveDate,
    base_currency: &str,
) -> PassiveIncomeForecast {
    payments.sort_by(|a, b| {
        a.date
            .cmp(&b.date)
            .then_with(|| b.amount.total_cmp(&a.amount))
            .then_with(|| a.label.cmp(&b.label))
    });
    let first = first_of_month(today);
    let mut months: Vec<PassiveIncomeMonth> = (0..FORECAST_MONTHS)
        .map(|i| PassiveIncomeMonth {
            month: add_months(first, i).format("%Y-%m").to_string(),
            ..PassiveIncomeMonth::default()
        })
        .collect();
    let mut forecast = PassiveIncomeForecast {
        base_currency: base_currency.to_string(),
        start_date: today.to_string(),
        end_date: horizon_end(today).to_string(),
        ..PassiveIncomeForecast::default()
    };
    for payment in &payments {
        let Some(month) = months
            .iter_mut()
            .find(|m| payment.date.starts_with(&m.month))
        else {
            continue;
        };
        let confirmed = payment.status == PaymentStatus::Confirmed;
        let slot = match (payment.source, confirmed) {
            (PassiveIncomeSource::Interest, true) => &mut month.interest_confirmed,
            (PassiveIncomeSource::Interest, false) => &mut month.interest_estimated,
            (PassiveIncomeSource::Dividend, true) => &mut month.dividends_confirmed,
            (PassiveIncomeSource::Dividend, false) => &mut month.dividends_estimated,
        };
        *slot += payment.amount;
        month.total += payment.amount;
        forecast.total += payment.amount;
        match payment.source {
            PassiveIncomeSource::Interest => forecast.interest_total += payment.amount,
            PassiveIncomeSource::Dividend => forecast.dividends_total += payment.amount,
        }
        if confirmed {
            forecast.confirmed_total += payment.amount;
        }
    }
    forecast.months = months;
    forecast.payments = payments;
    forecast
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::treasury::recurring::{detect, Movement};

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn interest(account: &str, day: NaiveDate, amount: f64, label: &str) -> Movement {
        Movement {
            account_id: account.into(),
            day,
            amount,
            label: label.into(),
            interest: true,
        }
    }

    fn payment(
        date: &str,
        source: PassiveIncomeSource,
        status: PaymentStatus,
        amount: f64,
    ) -> PassiveIncomePayment {
        PassiveIncomePayment {
            date: date.into(),
            date_is_payment: true,
            source,
            status,
            amount_is_known: status == PaymentStatus::Confirmed,
            cadence: Some(PaymentCadence::Quarterly),
            account_id: "broker".into(),
            account_name: "Broker".into(),
            asset_id: Some("asset".into()),
            symbol: Some("ABC".into()),
            label: "ABC Corp".into(),
            amount,
            native_amount: amount,
            native_currency: "EUR".into(),
            ex_date: None,
            amount_per_share: None,
            quantity: None,
            past_min: None,
            past_max: None,
            past_payments: 0,
            recurrence_id: None,
        }
    }

    #[test]
    fn the_horizon_is_the_current_month_and_eleven_more() {
        assert_eq!(horizon_end(date(2026, 12, 19)), date(2027, 11, 30));
        assert_eq!(horizon_end(date(2026, 1, 1)), date(2026, 12, 31));
    }

    #[test]
    fn yearly_interest_across_the_new_year_lands_in_its_month() {
        let today = date(2026, 12, 19);
        // One passbook paid on the last days of December, another on 2 January.
        let movements = vec![
            interest("passbook", date(2024, 12, 31), 300.0, "INTERETS 2024"),
            interest("passbook", date(2025, 12, 31), 240.0, "INTERETS 2025"),
            interest("savings", date(2025, 1, 2), 80.0, "INTERETS 2024"),
            interest("savings", date(2026, 1, 2), 60.0, "INTERETS 2025"),
        ];
        let recurrences = detect(&movements, today);
        let payments = interest_payments(
            &recurrences,
            &BTreeSet::new(),
            horizon_end(today),
            "EUR",
            |id| id.to_uppercase(),
        );
        let forecast = assemble(payments, today, "EUR");
        assert_eq!(forecast.months.len(), 12);
        assert_eq!(forecast.months[0].month, "2026-12");
        assert_eq!(forecast.months[0].interest_estimated, 270.0);
        assert_eq!(forecast.months[1].interest_estimated, 70.0);
        assert_eq!(forecast.total, 340.0);
        assert_eq!(forecast.payments[0].date, "2026-12-31");
        assert_eq!(forecast.payments[0].account_name, "PASSBOOK");
        assert_eq!(
            (forecast.payments[0].past_min, forecast.payments[0].past_max),
            (Some(240.0), Some(300.0))
        );
        assert_eq!(forecast.payments[1].date, "2027-01-02");
        // The next ones, on 31 December 2027 and 2 January 2028, are past the horizon.
        assert_eq!(forecast.payments.len(), 2);
    }

    #[test]
    fn monthly_interest_fills_every_month_and_a_dismissed_one_none() {
        let today = date(2026, 12, 19);
        let movements: Vec<Movement> = (1..=11)
            .map(|month| interest("savings", date(2026, month, 28), 4.0, "INTERETS"))
            .collect();
        let recurrences = detect(&movements, today);
        assert_eq!(recurrences.len(), 1);
        let payments = interest_payments(
            &recurrences,
            &BTreeSet::new(),
            horizon_end(today),
            "EUR",
            str::to_string,
        );
        let forecast = assemble(payments, today, "EUR");
        assert!(forecast.months.iter().all(|m| m.interest_estimated == 4.0));
        assert_eq!(forecast.total, 48.0);
        assert_eq!(forecast.payments[0].cadence, Some(PaymentCadence::Monthly));

        let dismissed = [recurrences[0].id.clone()].into_iter().collect();
        assert!(
            interest_payments(&recurrences, &dismissed, horizon_end(today), "EUR", |_| {
                String::new()
            })
            .is_empty()
        );
        // A recurring outflow is no income.
        let fees: Vec<Movement> = movements
            .iter()
            .map(|m| Movement {
                amount: -m.amount,
                ..m.clone()
            })
            .collect();
        let recurrences = detect(&fees, today);
        assert!(interest_payments(
            &recurrences,
            &BTreeSet::new(),
            horizon_end(today),
            "EUR",
            str::to_string
        )
        .is_empty());
    }

    #[test]
    fn a_confirmed_payment_replaces_the_estimate_beside_it() {
        let mut payments = vec![
            payment(
                "2027-01-10",
                PassiveIncomeSource::Dividend,
                PaymentStatus::Estimated,
                10.0,
            ),
            payment(
                "2027-01-14",
                PassiveIncomeSource::Dividend,
                PaymentStatus::Confirmed,
                12.0,
            ),
            payment(
                "2027-04-10",
                PassiveIncomeSource::Dividend,
                PaymentStatus::Estimated,
                10.0,
            ),
        ];
        drop_replaced_estimates(&mut payments);
        assert_eq!(payments.len(), 2);
        let forecast = assemble(payments, date(2026, 12, 19), "EUR");
        assert_eq!(forecast.months[1].dividends_confirmed, 12.0);
        assert_eq!(forecast.months[4].dividends_estimated, 10.0);
        assert_eq!((forecast.total, forecast.confirmed_total), (22.0, 12.0));
        assert_eq!(forecast.dividends_total, 22.0);
    }
}
