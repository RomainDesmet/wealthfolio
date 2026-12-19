//! The twelve months ahead: the payments gathered month by month, an estimate left out
//! where a confirmed payment stands in for it.

use chrono::{Datelike, Duration, NaiveDate};

use super::model::{
    PassiveIncomeForecast, PassiveIncomeMonth, PassiveIncomePayment, PassiveIncomeSource,
    PaymentCadence, PaymentStatus,
};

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

/// The forecast's first month: the current one, unless today is its last day. Payments
/// start tomorrow, so a month with none of its days left would leave eleven.
fn first_month(today: NaiveDate) -> NaiveDate {
    first_of_month(today + Duration::days(1))
}

/// The last day the forecast covers: the end of its twelfth month.
pub(crate) fn horizon_end(today: NaiveDate) -> NaiveDate {
    add_months(first_month(today), FORECAST_MONTHS) - Duration::days(1)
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

/// Whether `confirmed` is the payment `estimate` foresaw: a dividend of the same holding,
/// or an occurrence of the same interest rhythm (an account may have several: a monthly
/// interest recorded ahead is not its yearly bonus).
fn stands_in_for(confirmed: &PassiveIncomePayment, estimate: &PassiveIncomePayment) -> bool {
    confirmed.source == estimate.source
        && confirmed.account_id == estimate.account_id
        && match estimate.source {
            PassiveIncomeSource::Dividend => {
                estimate.asset_id.is_some() && confirmed.asset_id == estimate.asset_id
            }
            PassiveIncomeSource::Interest => {
                estimate.recurrence_id.is_some()
                    && confirmed.recurrence_id == estimate.recurrence_id
            }
        }
}

/// Leaves out the estimates a confirmed payment stands in for (see `stands_in_for`): those
/// within half a period of it.
pub(crate) fn drop_replaced_estimates(payments: &mut Vec<PassiveIncomePayment>) {
    let day = |p: &PassiveIncomePayment| NaiveDate::parse_from_str(&p.date, "%Y-%m-%d").ok();
    let confirmed: Vec<(PassiveIncomePayment, NaiveDate)> = payments
        .iter()
        .filter(|p| p.status == PaymentStatus::Confirmed)
        .filter_map(|p| Some((p.clone(), day(p)?)))
        .collect();
    payments.retain(|p| {
        if p.status == PaymentStatus::Confirmed {
            return true;
        }
        let Some(estimated) = day(p) else {
            return true;
        };
        let half = cadence_days(p.cadence) / 2;
        !confirmed.iter().any(|(c, confirmed_day)| {
            stands_in_for(c, p) && (estimated - *confirmed_day).num_days().abs() <= half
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
    let first = first_month(today);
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

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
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
            amount_from_last: false,
            recurrence_id: None,
        }
    }

    #[test]
    fn the_horizon_is_the_current_month_and_eleven_more() {
        assert_eq!(horizon_end(date(2026, 12, 19)), date(2027, 11, 30));
        assert_eq!(horizon_end(date(2026, 1, 1)), date(2026, 12, 31));
    }

    #[test]
    fn on_a_month_s_last_day_the_twelve_months_start_tomorrow() {
        let today = date(2026, 12, 31);
        assert_eq!(horizon_end(today), date(2027, 12, 31));
        let forecast = assemble(
            vec![payment(
                "2027-12-15",
                PassiveIncomeSource::Dividend,
                PaymentStatus::Estimated,
                10.0,
            )],
            today,
            "EUR",
        );
        assert_eq!(forecast.months.len(), 12);
        assert_eq!(forecast.months[0].month, "2027-01");
        assert_eq!(forecast.months[11].dividends_estimated, 10.0);
        assert_eq!(forecast.end_date, "2027-12-31");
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

    #[test]
    fn recorded_interest_only_replaces_its_own_rhythm() {
        let interest =
            |date: &str, status, recurrence: Option<&str>, cadence| PassiveIncomePayment {
                source: PassiveIncomeSource::Interest,
                asset_id: None,
                symbol: None,
                cadence,
                recurrence_id: recurrence.map(str::to_string),
                ..payment(date, PassiveIncomeSource::Interest, status, 5.0)
            };
        let mut payments = vec![
            // The same savings account: interest every month, a bonus once a year.
            interest(
                "2027-01-31",
                PaymentStatus::Estimated,
                Some("monthly"),
                Some(PaymentCadence::Monthly),
            ),
            interest(
                "2026-12-31",
                PaymentStatus::Estimated,
                Some("yearly"),
                Some(PaymentCadence::Yearly),
            ),
            interest(
                "2027-01-30",
                PaymentStatus::Confirmed,
                Some("monthly"),
                None,
            ),
            // Recorded, but of no rhythm: it replaces nothing.
            interest("2026-12-30", PaymentStatus::Confirmed, None, None),
        ];
        drop_replaced_estimates(&mut payments);
        let left: Vec<(&str, PaymentStatus)> = payments
            .iter()
            .map(|p| (p.date.as_str(), p.status))
            .collect();
        assert_eq!(
            left,
            vec![
                ("2026-12-31", PaymentStatus::Estimated),
                ("2027-01-30", PaymentStatus::Confirmed),
                ("2026-12-30", PaymentStatus::Confirmed),
            ]
        );
    }
}
