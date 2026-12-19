//! A holding's coming dividends, from its past ones: their rhythm, their usual amount per
//! share, the delay from the ex-date to the payment, and the next one once announced.

use chrono::{Datelike, Duration, NaiveDate};

use super::model::PaymentCadence;

/// A dividend per share. From the market data providers `day` is the ex-dividend date;
/// from the user's own activities it is the payment date.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PerShare {
    pub day: NaiveDate,
    pub amount: f64,
}

/// The next dividend as the company announced it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Announcement {
    pub ex_date: Option<NaiveDate>,
    pub payment_date: Option<NaiveDate>,
}

/// One coming dividend of a holding.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ComingDividend {
    pub ex_date: NaiveDate,
    /// The payment date, or the ex-date when no delay is known.
    pub date: NaiveDate,
    pub date_is_payment: bool,
    pub per_share: f64,
    pub confirmed: bool,
    pub amount_is_known: bool,
}

/// A holding's dividend rhythm and its coming payments.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct DividendProjection {
    pub cadence: Option<PaymentCadence>,
    /// How many past dividends the amount per share is read from.
    pub past_payments: u32,
    pub coming: Vec<ComingDividend>,
}

fn months(cadence: PaymentCadence) -> i32 {
    match cadence {
        PaymentCadence::Weekly => 0,
        PaymentCadence::Monthly => 1,
        PaymentCadence::Quarterly => 3,
        PaymentCadence::SemiAnnual => 6,
        PaymentCadence::Yearly => 12,
    }
}

fn period_days(cadence: PaymentCadence) -> i64 {
    match cadence {
        PaymentCadence::Weekly => 7,
        PaymentCadence::Monthly => 30,
        PaymentCadence::Quarterly => 91,
        PaymentCadence::SemiAnnual => 182,
        PaymentCadence::Yearly => 365,
    }
}

/// The dividend rhythm a median gap between ex-dates stands for. Companies keep to their
/// calendar loosely: a quarter may last ten weeks or fifteen.
fn cadence_of_gap(days: i64) -> Option<PaymentCadence> {
    match days {
        20..=45 => Some(PaymentCadence::Monthly),
        60..=125 => Some(PaymentCadence::Quarterly),
        150..=220 => Some(PaymentCadence::SemiAnnual),
        300..=430 => Some(PaymentCadence::Yearly),
        _ => None,
    }
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(|a, b| a.total_cmp(b));
    let middle = values.len() / 2;
    if values.len().is_multiple_of(2) {
        (values[middle - 1] + values[middle]) / 2.0
    } else {
        values[middle]
    }
}

/// `day` moved by `months`, on the same day or the month's last when shorter.
fn shift_months(day: NaiveDate, months: i32) -> NaiveDate {
    let index = day.year() * 12 + day.month0() as i32 + months;
    let (year, month) = (index.div_euclid(12), index.rem_euclid(12) as u32 + 1);
    (1..=day.day())
        .rev()
        .find_map(|d| NaiveDate::from_ymd_opt(year, month, d))
        .unwrap_or(day)
}

/// The usual delay between an ex-date and the payment the user recorded for it: each
/// payment against the latest ex-date at most two months before it. `None` without any.
pub(crate) fn observed_delay(ex_dates: &[NaiveDate], paid: &[NaiveDate]) -> Option<i64> {
    let mut delays: Vec<f64> = paid
        .iter()
        .filter_map(|day| {
            ex_dates
                .iter()
                .filter(|ex| *ex <= day && (*day - **ex).num_days() <= 60)
                .max()
                .map(|ex| (*day - *ex).num_days() as f64)
        })
        .collect();
    (!delays.is_empty()).then(|| median(&mut delays).round() as i64)
}

/// The dividends `history` (oldest first) leads to, paid in `(today, until]`.
///
/// The rhythm is the median gap of the last ex-dates; a single dividend in the past
/// thirteen months counts as a yearly one. The amount per share is the median of the
/// past year's, which leaves a special dividend out. A rhythm that stopped (no dividend
/// for half a period more than usual) projects nothing, unless a new one is announced.
/// `delay` is the days from an ex-date to its payment: the announced one's when the
/// company published both dates, else `observed_delay`, else unknown (the ex-date is then
/// shown). A past ex-date whose payment is still to come is confirmed, with its amount.
pub(crate) fn project(
    history: &[PerShare],
    announcement: Announcement,
    delay: Option<i64>,
    today: NaiveDate,
    until: NaiveDate,
) -> DividendProjection {
    let Some(last) = history.last().copied() else {
        return DividendProjection::default();
    };
    let gaps: Vec<f64> = history
        .windows(2)
        .rev()
        .take(6)
        .map(|pair| (pair[1].day - pair[0].day).num_days() as f64)
        .collect();
    let cadence = if gaps.is_empty() {
        ((today - last.day).num_days() <= 400).then_some(PaymentCadence::Yearly)
    } else {
        cadence_of_gap(median(&mut gaps.clone()).round() as i64)
    };
    let Some(cadence) = cadence else {
        return DividendProjection::default();
    };
    let year: Vec<f64> = history
        .iter()
        .filter(|d| d.day > last.day - Duration::days(period_days(PaymentCadence::Yearly) - 10))
        .map(|d| d.amount)
        .filter(|amount| *amount > 0.0)
        .collect();
    if year.is_empty() {
        return DividendProjection::default();
    }
    let per_share = median(&mut year.clone());

    // A new dividend the company declared, after the last one in the history.
    let announced = announcement.ex_date.filter(|ex| *ex > last.day);
    let delay = match (announcement.ex_date, announcement.payment_date) {
        (Some(ex), Some(paid)) if paid >= ex && (paid - ex).num_days() <= 120 => {
            Some((paid - ex).num_days())
        }
        _ => delay,
    };
    let silence = (today - announced.unwrap_or(last.day)).num_days();
    if silence > period_days(cadence) * 3 / 2 + period_days(cadence) / 4 {
        return DividendProjection {
            cadence: Some(cadence),
            ..DividendProjection::default()
        };
    }

    let pay = |ex: NaiveDate| match delay {
        Some(days) => (ex + Duration::days(days), true),
        None => (ex, false),
    };
    let mut coming = Vec::new();
    // The last dividend's payment may still be on its way.
    if announced.is_none() {
        let paid = announcement
            .payment_date
            .filter(|_| announcement.ex_date == Some(last.day));
        let (date, date_is_payment) = paid.map(|d| (d, true)).unwrap_or_else(|| pay(last.day));
        if date > today && date <= until && last.amount > 0.0 {
            coming.push(ComingDividend {
                ex_date: last.day,
                date,
                date_is_payment,
                per_share: last.amount,
                confirmed: true,
                amount_is_known: true,
            });
        }
    }
    let anchor = match announced {
        Some(ex) => {
            let (date, date_is_payment) = announcement
                .payment_date
                .filter(|paid| *paid >= ex)
                .map(|d| (d, true))
                .unwrap_or_else(|| pay(ex));
            if date > today && date <= until {
                coming.push(ComingDividend {
                    ex_date: ex,
                    date,
                    date_is_payment,
                    per_share,
                    confirmed: true,
                    amount_is_known: false,
                });
            }
            ex
        }
        None => last.day,
    };
    for k in 1.. {
        let ex = shift_months(anchor, months(cadence) * k);
        let (date, date_is_payment) = pay(ex);
        if date > until {
            break;
        }
        if date > today {
            coming.push(ComingDividend {
                ex_date: ex,
                date,
                date_is_payment,
                per_share,
                confirmed: false,
                amount_is_known: false,
            });
        }
    }
    DividendProjection {
        cadence: Some(cadence),
        past_payments: year.len() as u32,
        coming,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn quarterly(from: NaiveDate, count: i32, amount: f64) -> Vec<PerShare> {
        (0..count)
            .map(|k| PerShare {
                day: shift_months(from, 3 * k),
                amount,
            })
            .collect()
    }

    #[test]
    fn a_quarterly_payer_is_projected_a_year_ahead() {
        // Ex-dates mid-March, June, September, December, paid three weeks later.
        let history = quarterly(date(2025, 3, 14), 8, 0.5);
        let today = date(2026, 12, 19);
        let until = date(2027, 11, 30);
        let projection = project(&history, Announcement::default(), Some(21), today, until);
        assert_eq!(projection.cadence, Some(PaymentCadence::Quarterly));
        assert_eq!(projection.past_payments, 4);
        let dates: Vec<NaiveDate> = projection.coming.iter().map(|c| c.date).collect();
        // The December ex-date's payment is still to come: confirmed, with its amount.
        assert_eq!(
            dates,
            vec![
                date(2027, 1, 4),
                date(2027, 4, 4),
                date(2027, 7, 5),
                date(2027, 10, 5)
            ]
        );
        assert!(projection.coming[0].confirmed && projection.coming[0].amount_is_known);
        assert!(projection.coming[1..].iter().all(|c| !c.confirmed));
        assert!(projection.coming.iter().all(|c| c.per_share == 0.5));
    }

    #[test]
    fn an_announced_dividend_is_confirmed_and_moves_the_next_ones() {
        let history = quarterly(date(2025, 12, 20), 4, 0.8);
        let today = date(2026, 12, 19);
        let announcement = Announcement {
            ex_date: Some(date(2027, 1, 5)),
            payment_date: Some(date(2027, 1, 12)),
        };
        let projection = project(&history, announcement, None, today, date(2027, 11, 30));
        let first = projection.coming[0];
        assert_eq!(
            (first.ex_date, first.date),
            (date(2027, 1, 5), date(2027, 1, 12))
        );
        assert!(first.confirmed && first.date_is_payment && !first.amount_is_known);
        // The published delay carries to the estimated ones.
        assert_eq!(projection.coming[1].ex_date, date(2027, 4, 5));
        assert_eq!(projection.coming[1].date, date(2027, 4, 12));
        assert!(!projection.coming[1].confirmed);
    }

    #[test]
    fn without_a_known_delay_the_ex_date_is_shown() {
        let history = quarterly(date(2025, 3, 10), 7, 1.0);
        let projection = project(
            &history,
            Announcement::default(),
            None,
            date(2026, 12, 19),
            date(2027, 11, 30),
        );
        assert_eq!(projection.coming[0].date, date(2027, 3, 10));
        assert!(!projection.coming[0].date_is_payment);
    }

    #[test]
    fn a_special_dividend_does_not_change_the_usual_amount() {
        let mut history: Vec<PerShare> = (0..12)
            .map(|k| PerShare {
                day: shift_months(date(2026, 1, 8), k),
                amount: 0.25,
            })
            .collect();
        history.insert(
            6,
            PerShare {
                day: date(2026, 6, 20),
                amount: 0.9,
            },
        );
        let projection = project(
            &history,
            Announcement::default(),
            Some(10),
            date(2026, 12, 19),
            date(2027, 11, 30),
        );
        assert_eq!(projection.cadence, Some(PaymentCadence::Monthly));
        assert!(projection.coming.iter().all(|c| c.per_share == 0.25));
        // December's was paid yesterday: January to November.
        assert_eq!(projection.coming.len(), 11);
    }

    #[test]
    fn a_stopped_dividend_or_none_projects_nothing() {
        let history = quarterly(date(2024, 3, 14), 4, 0.5);
        let projection = project(
            &history,
            Announcement::default(),
            Some(21),
            date(2026, 12, 19),
            date(2027, 11, 30),
        );
        assert!(projection.coming.is_empty());
        assert!(project(
            &[],
            Announcement::default(),
            None,
            date(2026, 12, 19),
            date(2027, 11, 30)
        )
        .coming
        .is_empty());
    }

    #[test]
    fn a_single_recent_dividend_counts_as_yearly() {
        let history = vec![PerShare {
            day: date(2026, 5, 20),
            amount: 2.0,
        }];
        let projection = project(
            &history,
            Announcement::default(),
            Some(5),
            date(2026, 12, 19),
            date(2027, 11, 30),
        );
        assert_eq!(projection.cadence, Some(PaymentCadence::Yearly));
        assert_eq!(projection.coming.len(), 1);
        assert_eq!(projection.coming[0].date, date(2027, 5, 25));
    }

    #[test]
    fn the_delay_is_read_from_the_recorded_payments() {
        let ex = [date(2026, 3, 13), date(2026, 6, 12), date(2026, 9, 11)];
        let paid = [date(2026, 4, 2), date(2026, 7, 3), date(2026, 10, 1)];
        assert_eq!(observed_delay(&ex, &paid), Some(20));
        assert_eq!(observed_delay(&ex, &[date(2025, 1, 1)]), None);
    }
}
