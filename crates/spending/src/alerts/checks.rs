//! The alert checks, as pure functions of the figures the other screens already compute:
//! the service gathers those figures, these decide what deserves a look.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use chrono::{Datelike, Duration, NaiveDate};

use super::model::{
    Alert, AlertDismissals, AlertKind, AlertSeverity, AlertUnit, ConcentrationSettings,
    EnvelopeSettings, LargeDebitSettings, StaleAccountSettings, UnusualSpendingSettings,
};
use crate::treasury::{LiquidityLevel, TreasuryReport};

/// The debits a usual large debit is read from must be at least this many.
pub(crate) const MIN_HISTORY_DEBITS: usize = 20;
/// The share of an account's debits a "usual large debit" sits above: its 90th percentile.
const USUAL_LARGE_DEBIT_PERCENTILE: f64 = 0.9;
/// The debits history a usual large debit is read from, before the window, in days.
const DEBIT_HISTORY_DAYS: i64 = 365;
/// An account counts as updated every month when, in the year before its last update, at
/// least this many months had an update.
pub(crate) const MONTHLY_MIN_MONTHS: usize = 8;
/// The months of history an unusual month is compared with.
const SPENDING_HISTORY_MONTHS: u32 = 12;
/// A change below these leaves a dismissed alert dismissed.
const MATERIAL_AMOUNT_SHARE: f64 = 0.10;
const MATERIAL_AMOUNT_FLOOR: f64 = 10.0;
const MATERIAL_PERCENT_POINTS: f64 = 2.0;

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn money(value: f64, currency: &str) -> String {
    format!("{value:.2} {currency}")
}

fn month_key(day: NaiveDate) -> String {
    format!("{:04}-{:02}", day.year(), day.month())
}

/// The first day of the month `delta` months from `day`'s.
fn month_start(day: NaiveDate, delta: i32) -> NaiveDate {
    let index = day.year() * 12 + day.month0() as i32 + delta;
    NaiveDate::from_ymd_opt(index.div_euclid(12), index.rem_euclid(12) as u32 + 1, 1)
        .expect("the first of a month is a valid date")
}

fn median(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mid = sorted.len() / 2;
    Some(if sorted.len().is_multiple_of(2) {
        (sorted[mid - 1] + sorted[mid]) / 2.0
    } else {
        sorted[mid]
    })
}

/// The `p` quantile (0–1), interpolated between the closest ranks.
fn quantile(values: &[f64], p: f64) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = p.clamp(0.0, 1.0) * (sorted.len() - 1) as f64;
    let low = rank.floor() as usize;
    let high = rank.ceil() as usize;
    Some(sorted[low] + (sorted[high] - sorted[low]) * (rank - low as f64))
}

// ----------------------------------------------------------------------------------------
// Low balance: the Treasury forecast
// ----------------------------------------------------------------------------------------

/// The accounts the Treasury forecast takes under zero, and the everyday accounts under the
/// threshold, within `horizon_days`. A card owes money by nature and never alerts.
pub(crate) fn low_balance_alerts(
    report: &TreasuryReport,
    threshold: f64,
    horizon_days: u32,
) -> Vec<Alert> {
    let forecast = &report.forecast;
    let limit = forecast.dates.len().min(horizon_days as usize + 1);
    if limit == 0 {
        return vec![];
    }
    let last_date = forecast.dates[limit - 1].as_str();
    let currency = report.base_currency.as_str();
    let accounts: HashMap<&str, (&str, LiquidityLevel)> = report
        .accounts
        .iter()
        .map(|a| (a.id.as_str(), (a.name.as_str(), a.level)))
        .collect();
    let mut alerts = Vec::new();
    let mut accounts_below_zero: HashSet<&str> = HashSet::new();

    for path in &forecast.accounts {
        let Some((name, level)) = accounts.get(path.account_id.as_str()) else {
            continue;
        };
        if *level == LiquidityLevel::Card {
            continue;
        }
        // The Treasury's own crossing day, kept when it falls within the horizon.
        let Some(day) = path
            .first_below_zero
            .as_deref()
            .filter(|day| *day <= last_date)
        else {
            continue;
        };
        let lowest = path
            .expected
            .iter()
            .take(limit)
            .copied()
            .fold(f64::INFINITY, f64::min);
        if !lowest.is_finite() {
            continue;
        }
        accounts_below_zero.insert(path.account_id.as_str());
        alerts.push(Alert {
            id: format!("{}:{}", AlertKind::LowBalance.as_str(), path.account_id),
            kind: AlertKind::LowBalance,
            severity: AlertSeverity::Error,
            code: "below_zero".into(),
            subject: name.to_string(),
            subject_id: Some(path.account_id.clone()),
            figure: round2(lowest),
            unit: AlertUnit::Amount,
            reference: Some(0.0),
            currency: Some(currency.to_string()),
            date: Some(day.to_string()),
            month: None,
            detail: None,
            link: "/?tab=treasury".into(),
            message: format!(
                "The Treasury forecast takes the account {name} below zero around {day}; its lowest projected balance within {horizon_days} days is {}.",
                money(lowest, currency)
            ),
            watch_value: round2(lowest),
        });
    }

    let everyday = &forecast.everyday;
    let Some(start) = everyday.expected.first().copied() else {
        return alerts;
    };
    let names: Vec<&str> = everyday
        .account_ids
        .iter()
        .filter_map(|id| accounts.get(id.as_str()).map(|(name, _)| *name))
        .collect();
    let subject = names.join(", ");
    let crossing = |values: &[f64], floor: f64| {
        values
            .iter()
            .take(limit)
            .position(|value| *value < floor)
            .map(|i| {
                let lowest = values
                    .iter()
                    .take(limit)
                    .copied()
                    .fold(f64::INFINITY, f64::min);
                (forecast.dates[i].clone(), lowest)
            })
    };
    let everyday_alert =
        |severity, code: &str, day: String, lowest: f64, floor: f64, message| Alert {
            id: format!("{}:everyday", AlertKind::LowBalance.as_str()),
            kind: AlertKind::LowBalance,
            severity,
            code: code.to_string(),
            subject: subject.clone(),
            subject_id: None,
            figure: round2(lowest),
            unit: AlertUnit::Amount,
            reference: Some(round2(floor)),
            currency: Some(currency.to_string()),
            date: Some(day),
            month: None,
            detail: None,
            link: "/?tab=treasury".into(),
            message,
            watch_value: round2(lowest),
        };
    if threshold > 0.0 && start >= threshold {
        if let Some((day, lowest)) = crossing(&everyday.expected, threshold) {
            let message = format!(
                "The Treasury forecast takes the everyday accounts ({subject}) below {} around {day}; lowest projected balance {}.",
                money(threshold, currency),
                money(lowest, currency)
            );
            alerts.push(everyday_alert(
                AlertSeverity::Warning,
                "below_threshold",
                day,
                lowest,
                threshold,
                message,
            ));
            return alerts;
        }
    }
    // The expected path stays above: the range's low side may not.
    let floor = threshold.max(0.0);
    let an_account_is_already_flagged = everyday
        .account_ids
        .iter()
        .any(|id| accounts_below_zero.contains(id.as_str()));
    if everyday.ranged && start >= floor && !an_account_is_already_flagged {
        if let Some((day, lowest)) = crossing(&everyday.low, floor) {
            let message = format!(
                "In the low side of the Treasury forecast's range, the everyday accounts ({subject}) could go below {} around {day}.",
                money(floor, currency)
            );
            alerts.push(everyday_alert(
                AlertSeverity::Info,
                "possibly_below",
                day,
                lowest,
                floor,
                message,
            ));
        }
    }
    alerts
}

// ----------------------------------------------------------------------------------------
// Unusual spending: the Spending report's months by category
// ----------------------------------------------------------------------------------------

/// The categories whose spending in the last complete month (the month before `today`'s)
/// exceeds `ratio` times their median month. The median is taken over the months with
/// spending among the twelve before, and a category needs `min_history_months` of them.
/// The month in progress is never judged: it is not complete.
pub(crate) fn unusual_spending_alerts(
    by_month: &BTreeMap<String, HashMap<String, f64>>,
    names: &HashMap<String, String>,
    today: NaiveDate,
    settings: &UnusualSpendingSettings,
    currency: &str,
) -> Vec<Alert> {
    let target_start = month_start(today, -1);
    let target = month_key(target_start);
    let Some(spent) = by_month.get(&target) else {
        return vec![];
    };
    let history: Vec<String> = (1..=SPENDING_HISTORY_MONTHS as i32)
        .map(|back| month_key(month_start(target_start, -back)))
        .collect();
    let mut alerts = Vec::new();
    for (category_id, amount) in spent {
        let amount = *amount;
        let Some(name) = names.get(category_id) else {
            continue;
        };
        if !amount.is_finite() || amount <= 0.0 {
            continue;
        }
        let months: Vec<f64> = history
            .iter()
            .filter_map(|month| by_month.get(month)?.get(category_id).copied())
            .filter(|value| value.is_finite() && *value > 0.0)
            .collect();
        if months.len() < settings.min_history_months as usize {
            continue;
        }
        let Some(usual) = median(&months) else {
            continue;
        };
        if amount <= settings.ratio * usual || amount - usual < settings.min_excess {
            continue;
        }
        alerts.push(Alert {
            id: format!(
                "{}:{category_id}:{target}",
                AlertKind::UnusualSpending.as_str()
            ),
            kind: AlertKind::UnusualSpending,
            severity: AlertSeverity::Warning,
            code: "above_median".into(),
            subject: name.clone(),
            subject_id: Some(category_id.clone()),
            figure: round2(amount),
            unit: AlertUnit::Amount,
            reference: Some(round2(usual)),
            currency: Some(currency.to_string()),
            date: None,
            month: Some(target.clone()),
            detail: None,
            link: "/?tab=spending".into(),
            message: format!(
                "Spending in {name} reached {} in {target}, {:.1} times its median month of the year before ({}).",
                money(amount, currency),
                amount / usual,
                money(usual, currency)
            ),
            watch_value: round2(amount),
        });
    }
    alerts
}

// ----------------------------------------------------------------------------------------
// Large debit: the spending accounts' debits
// ----------------------------------------------------------------------------------------

/// One debit of a spending account, in the account's currency.
#[derive(Debug, Clone)]
pub(crate) struct Debit {
    pub activity_id: String,
    pub account_id: String,
    pub account_name: String,
    pub day: NaiveDate,
    /// Positive.
    pub amount: f64,
    pub currency: String,
    pub label: Option<String>,
}

/// The debits of the last `window_days` (today included) above `multiple` times the
/// account's usual large debit: the 90th percentile of its debits over the year before the
/// window, read from at least [`MIN_HISTORY_DEBITS`] of them.
pub(crate) fn large_debit_alerts(
    debits: &[Debit],
    today: NaiveDate,
    settings: &LargeDebitSettings,
) -> Vec<Alert> {
    let window_start = today - Duration::days(settings.window_days.max(1) as i64 - 1);
    let history_start = window_start - Duration::days(DEBIT_HISTORY_DAYS);
    let mut history: HashMap<&str, Vec<f64>> = HashMap::new();
    for debit in debits {
        if debit.day >= history_start && debit.day < window_start && debit.amount > 0.0 {
            history
                .entry(debit.account_id.as_str())
                .or_default()
                .push(debit.amount);
        }
    }
    let usual: HashMap<&str, f64> = history
        .into_iter()
        .filter(|(_, amounts)| amounts.len() >= MIN_HISTORY_DEBITS)
        .filter_map(|(account, amounts)| {
            quantile(&amounts, USUAL_LARGE_DEBIT_PERCENTILE).map(|q| (account, q))
        })
        .filter(|(_, q)| *q > 0.0)
        .collect();
    let mut alerts = Vec::new();
    for debit in debits {
        if debit.day < window_start || debit.day > today {
            continue;
        }
        let Some(usual) = usual.get(debit.account_id.as_str()).copied() else {
            continue;
        };
        if debit.amount <= settings.multiple * usual {
            continue;
        }
        let label = debit
            .label
            .as_deref()
            .map(str::trim)
            .filter(|label| !label.is_empty())
            .map(|label| label.chars().take(80).collect::<String>());
        alerts.push(Alert {
            id: format!("{}:{}", AlertKind::LargeDebit.as_str(), debit.activity_id),
            kind: AlertKind::LargeDebit,
            severity: AlertSeverity::Warning,
            code: "above_usual".into(),
            subject: debit.account_name.clone(),
            subject_id: Some(debit.account_id.clone()),
            figure: round2(debit.amount),
            unit: AlertUnit::Amount,
            reference: Some(round2(usual)),
            currency: Some(debit.currency.clone()),
            date: Some(debit.day.to_string()),
            month: None,
            detail: label,
            link: format!(
                "/activities?account={}&activity={}",
                debit.account_id, debit.activity_id
            ),
            message: format!(
                "A debit of {} on {} on {}, {:.1} times the account's usual large debits ({}).",
                money(debit.amount, &debit.currency),
                debit.account_name,
                debit.day,
                debit.amount / usual,
                money(usual, &debit.currency)
            ),
            watch_value: round2(debit.amount),
        });
    }
    alerts
}

// ----------------------------------------------------------------------------------------
// Goals: the goal insights' status
// ----------------------------------------------------------------------------------------

/// A savings goal's status, as the goal insights compute it.
#[derive(Debug, Clone)]
pub(crate) struct GoalState {
    pub goal_id: String,
    pub title: String,
    pub compromised: bool,
    /// The target date has passed without reaching the target.
    pub past_due: bool,
    /// The share of the target projected on the target date, 0–1.
    pub projected_ratio: Option<f64>,
}

pub(crate) fn goal_alerts(goals: &[GoalState]) -> Vec<Alert> {
    goals
        .iter()
        .filter(|goal| goal.compromised)
        .map(|goal| {
            let percent = goal
                .projected_ratio
                .filter(|ratio| ratio.is_finite())
                .map(|ratio| round2(ratio * 100.0));
            let code = if goal.past_due {
                "past_due"
            } else {
                "compromised"
            };
            Alert {
                id: format!("{}:{}", AlertKind::GoalCompromised.as_str(), goal.goal_id),
                kind: AlertKind::GoalCompromised,
                severity: AlertSeverity::Warning,
                code: code.into(),
                subject: goal.title.clone(),
                subject_id: Some(goal.goal_id.clone()),
                figure: percent.unwrap_or(0.0),
                unit: AlertUnit::Percent,
                reference: None,
                currency: None,
                date: None,
                month: None,
                detail: None,
                link: format!("/goals/{}", goal.goal_id),
                message: match (goal.past_due, percent) {
                    (true, _) => format!(
                        "The goal {} is Compromised: its target date has passed without reaching the target.",
                        goal.title
                    ),
                    (false, Some(percent)) => format!(
                        "The goal {} is Compromised: {percent:.0}% of the target is projected on its target date.",
                        goal.title
                    ),
                    (false, None) => format!("The goal {} is Compromised.", goal.title),
                },
                watch_value: percent.unwrap_or(0.0),
            }
        })
        .collect()
}

// ----------------------------------------------------------------------------------------
// Envelope ceilings: the contribution limits of the year
// ----------------------------------------------------------------------------------------

/// One contribution limit of the year and what was deposited against it, in the base
/// currency.
#[derive(Debug, Clone)]
pub(crate) struct EnvelopeUse {
    pub limit_id: String,
    pub name: String,
    pub year: i32,
    pub limit: f64,
    pub used: f64,
}

pub(crate) fn envelope_alerts(
    envelopes: &[EnvelopeUse],
    settings: &EnvelopeSettings,
    currency: &str,
) -> Vec<Alert> {
    envelopes
        .iter()
        .filter(|envelope| envelope.limit > 0.0 && envelope.used.is_finite())
        .filter_map(|envelope| {
            let percent = envelope.used / envelope.limit * 100.0;
            if percent < settings.percent {
                return None;
            }
            let full = percent >= 100.0;
            Some(Alert {
                id: format!(
                    "{}:{}",
                    AlertKind::EnvelopeNearlyFull.as_str(),
                    envelope.limit_id
                ),
                kind: AlertKind::EnvelopeNearlyFull,
                severity: if full {
                    AlertSeverity::Warning
                } else {
                    AlertSeverity::Info
                },
                code: if full { "full" } else { "nearly_full" }.into(),
                subject: envelope.name.clone(),
                subject_id: Some(envelope.limit_id.clone()),
                figure: round2(envelope.used),
                unit: AlertUnit::Amount,
                reference: Some(round2(envelope.limit)),
                currency: Some(currency.to_string()),
                date: None,
                month: None,
                detail: Some(envelope.year.to_string()),
                link: format!("/settings/contribution-limits/{}", envelope.limit_id),
                message: format!(
                    "{}: {percent:.0}% of the {} ceiling is used ({} of {}).",
                    envelope.name,
                    envelope.year,
                    money(envelope.used, currency),
                    money(envelope.limit, currency)
                ),
                watch_value: round2(envelope.used),
            })
        })
        .collect()
}

// ----------------------------------------------------------------------------------------
// Concentration: the look-through exposure's lines
// ----------------------------------------------------------------------------------------

/// One invested line of the look-through exposure, in the base currency.
#[derive(Debug, Clone)]
pub(crate) struct Line {
    pub asset_id: String,
    pub symbol: String,
    pub name: String,
    pub value: f64,
}

/// The lines whose share of the invested value is above the threshold.
pub(crate) fn concentration_alerts(
    lines: &[Line],
    total: f64,
    settings: &ConcentrationSettings,
) -> Vec<Alert> {
    if !total.is_finite() || total <= 0.0 {
        return vec![];
    }
    lines
        .iter()
        .filter(|line| line.value.is_finite() && line.value > 0.0)
        .filter_map(|line| {
            let percent = line.value / total * 100.0;
            if percent <= settings.percent {
                return None;
            }
            let label = if line.name.trim().is_empty() {
                line.symbol.clone()
            } else {
                line.name.clone()
            };
            Some(Alert {
                id: format!("{}:{}", AlertKind::Concentration.as_str(), line.asset_id),
                kind: AlertKind::Concentration,
                severity: AlertSeverity::Info,
                code: "above_share".into(),
                subject: label.clone(),
                subject_id: Some(line.asset_id.clone()),
                figure: round2(percent),
                unit: AlertUnit::Percent,
                reference: Some(settings.percent),
                currency: None,
                date: None,
                month: None,
                detail: (!line.symbol.is_empty() && line.symbol != label)
                    .then(|| line.symbol.clone()),
                link: format!("/holdings/{}", line.asset_id),
                message: format!(
                    "{label} weighs {percent:.1}% of the invested portfolio, above {:.0}%.",
                    settings.percent
                ),
                watch_value: round2(percent),
            })
        })
        .collect()
}

// ----------------------------------------------------------------------------------------
// Stale data: the accounts' updates
// ----------------------------------------------------------------------------------------

/// The days an account was updated: its activities and the balances or holdings entered.
#[derive(Debug, Clone)]
pub(crate) struct AccountUpdates {
    pub account_id: String,
    pub name: String,
    pub days: Vec<NaiveDate>,
}

/// The accounts updated in at least [`MONTHLY_MIN_MONTHS`] months of the year before their
/// last update, and not updated for more than `days` since.
pub(crate) fn stale_account_alerts(
    accounts: &[AccountUpdates],
    today: NaiveDate,
    settings: &StaleAccountSettings,
) -> Vec<Alert> {
    let mut alerts = Vec::new();
    for account in accounts {
        let Some(last) = account.days.iter().copied().filter(|d| *d <= today).max() else {
            continue;
        };
        let gap = (today - last).num_days();
        if gap <= settings.days as i64 {
            continue;
        }
        let year_before = last - Duration::days(365);
        let months: BTreeSet<String> = account
            .days
            .iter()
            .filter(|day| **day > year_before && **day <= last)
            .map(|day| month_key(*day))
            .collect();
        if months.len() < MONTHLY_MIN_MONTHS {
            continue;
        }
        alerts.push(Alert {
            id: format!("{}:{}", AlertKind::StaleAccount.as_str(), account.account_id),
            kind: AlertKind::StaleAccount,
            severity: AlertSeverity::Info,
            code: "no_update".into(),
            subject: account.name.clone(),
            subject_id: Some(account.account_id.clone()),
            figure: gap as f64,
            unit: AlertUnit::Days,
            reference: Some(settings.days as f64),
            currency: None,
            date: Some(last.to_string()),
            month: None,
            detail: None,
            link: format!("/accounts/{}", account.account_id),
            message: format!(
                "The account {} has had no new activity or balance for {gap} days (last on {last}), while it used to be updated every month.",
                account.name
            ),
            // The last update: a new one ends the alert, so it never moves while shown.
            watch_value: last.num_days_from_ce() as f64,
        });
    }
    alerts
}

// ----------------------------------------------------------------------------------------
// Order and dismissals
// ----------------------------------------------------------------------------------------

/// Most severe first, then in the checks' order.
pub(crate) fn sort_alerts(alerts: &mut [Alert]) {
    alerts.sort_by(|a, b| {
        b.severity
            .cmp(&a.severity)
            .then_with(|| a.kind.cmp(&b.kind))
            .then_with(|| a.id.cmp(&b.id))
    });
}

/// Whether the alert's figure moved enough since it was dismissed at `previous` to show
/// it again.
pub fn material_change(alert: &Alert, previous: f64) -> bool {
    let current = alert.watch_value;
    let change = (current - previous).abs();
    if alert.kind == AlertKind::StaleAccount {
        return change >= 0.5;
    }
    match alert.unit {
        AlertUnit::Amount => {
            change > (previous.abs() * MATERIAL_AMOUNT_SHARE).max(MATERIAL_AMOUNT_FLOOR)
        }
        AlertUnit::Percent => change >= MATERIAL_PERCENT_POINTS,
        AlertUnit::Days => change >= 1.0,
    }
}

/// The alerts to show and the ones dismissed, whose figure has not moved materially.
pub fn split_dismissed(
    alerts: Vec<Alert>,
    dismissals: &AlertDismissals,
) -> (Vec<Alert>, Vec<Alert>) {
    alerts.into_iter().partition(|alert| {
        dismissals
            .get(&alert.id)
            .is_none_or(|dismissal| material_change(alert, dismissal.watch_value))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alerts::model::{AlertDismissal, LowBalanceSettings};
    use crate::treasury::{
        TreasuryAccount, TreasuryAccountForecast, TreasuryForecast, TreasuryForecastPath,
    };
    use chrono::Utc;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    // ------------------------------- low balance -------------------------------

    fn account(id: &str, level: LiquidityLevel) -> TreasuryAccount {
        TreasuryAccount {
            id: id.into(),
            name: format!("Account {id}"),
            account_type: "CASH".into(),
            group: None,
            currency: "EUR".into(),
            level,
            level_is_set: false,
            balances: vec![],
            closing_balance: 0.0,
        }
    }

    /// A report whose forecast runs `days` days from 2026-03-01.
    fn report(
        accounts: Vec<TreasuryAccount>,
        paths: Vec<TreasuryAccountForecast>,
        everyday: TreasuryForecastPath,
        days: usize,
    ) -> TreasuryReport {
        let dates: Vec<String> = (0..days)
            .map(|i| (day(2026, 3, 1) + Duration::days(i as i64)).to_string())
            .collect();
        TreasuryReport {
            base_currency: "EUR".into(),
            calculation_quality: Default::default(),
            account_ids: accounts.iter().map(|a| a.id.clone()).collect(),
            start_date: "2026-03-01".into(),
            end_date: "2026-03-01".into(),
            opening_balance: 0.0,
            closing_balance: 0.0,
            flows: Default::default(),
            months: vec![],
            daily_balances: vec![],
            accounts,
            reserve: Default::default(),
            transfers: vec![],
            transfer_accounts: vec![],
            charges: vec![],
            forecast: TreasuryForecast {
                start_date: "2026-03-01".into(),
                dates,
                everyday,
                accounts: paths,
                recurrences: vec![],
                operations: vec![],
            },
        }
    }

    /// A path starting at `start` that drops by `step` a day.
    fn falling(start: f64, step: f64, days: usize) -> Vec<f64> {
        (0..days).map(|i| start - step * i as f64).collect()
    }

    fn first_under(values: &[f64], floor: f64) -> Option<String> {
        values
            .iter()
            .position(|v| *v < floor)
            .map(|i| (day(2026, 3, 1) + Duration::days(i as i64)).to_string())
    }

    #[test]
    fn an_account_going_under_zero_within_the_horizon_alerts_with_its_day() {
        let expected = falling(1_000.0, 25.0, 91); // under zero on day 41
        let report = report(
            vec![account("a", LiquidityLevel::Immediate)],
            vec![TreasuryAccountForecast {
                account_id: "a".into(),
                first_below_zero: first_under(&expected, 0.0),
                expected: expected.clone(),
            }],
            TreasuryForecastPath::default(),
            91,
        );
        let alerts = low_balance_alerts(&report, 0.0, 60);
        assert_eq!(alerts.len(), 1);
        let alert = &alerts[0];
        assert_eq!(alert.severity, AlertSeverity::Error);
        assert_eq!(alert.code, "below_zero");
        assert_eq!(alert.date.as_deref(), Some("2026-04-11"));
        // The lowest balance within the 60 days, not the 90.
        assert_eq!(alert.figure, 1_000.0 - 25.0 * 60.0);
        // Beyond the horizon: no alert.
        assert!(low_balance_alerts(&report, 0.0, 30).is_empty());
    }

    #[test]
    fn a_card_never_alerts() {
        let expected = falling(100.0, 50.0, 61);
        let report = report(
            vec![account("card", LiquidityLevel::Card)],
            vec![TreasuryAccountForecast {
                account_id: "card".into(),
                first_below_zero: first_under(&expected, 0.0),
                expected,
            }],
            TreasuryForecastPath::default(),
            61,
        );
        assert!(low_balance_alerts(&report, 0.0, 60).is_empty());
    }

    #[test]
    fn the_everyday_accounts_under_the_threshold_alert_as_a_warning() {
        let expected = falling(2_000.0, 20.0, 91); // under 1 000 on day 51
        let report = report(
            vec![account("a", LiquidityLevel::Immediate)],
            vec![],
            TreasuryForecastPath {
                account_ids: vec!["a".into()],
                expected: expected.clone(),
                low: expected.clone(),
                high: expected,
                ranged: false,
                possibly_below_zero: None,
            },
            91,
        );
        let alerts = low_balance_alerts(&report, 1_000.0, 60);
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].severity, AlertSeverity::Warning);
        assert_eq!(alerts[0].code, "below_threshold");
        assert_eq!(alerts[0].reference, Some(1_000.0));
        assert_eq!(alerts[0].date.as_deref(), Some("2026-04-21"));
        // A lower floor is not crossed within the 60 days.
        assert!(low_balance_alerts(&report, 500.0, 60).is_empty());
    }

    #[test]
    fn only_the_range_low_side_crossing_is_information() {
        let expected = vec![800.0; 61];
        let low = falling(800.0, 20.0, 61); // under zero on day 41
        let report = report(
            vec![account("a", LiquidityLevel::Immediate)],
            vec![],
            TreasuryForecastPath {
                account_ids: vec!["a".into()],
                expected: expected.clone(),
                low,
                high: expected,
                ranged: true,
                possibly_below_zero: None,
            },
            61,
        );
        let alerts = low_balance_alerts(&report, 0.0, 60);
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].severity, AlertSeverity::Info);
        assert_eq!(alerts[0].code, "possibly_below");
        // Without a range, the band says nothing.
        let mut unranged = report.clone();
        unranged.forecast.everyday.ranged = false;
        assert!(low_balance_alerts(&unranged, 0.0, 60).is_empty());
        // The defaults read 60 days.
        assert_eq!(LowBalanceSettings::default().horizon_days, 60);
    }

    // ------------------------------- unusual spending -------------------------------

    fn months(values: &[(&str, &str, f64)]) -> BTreeMap<String, HashMap<String, f64>> {
        let mut by_month: BTreeMap<String, HashMap<String, f64>> = BTreeMap::new();
        for (month, category, amount) in values {
            by_month
                .entry(month.to_string())
                .or_default()
                .insert(category.to_string(), *amount);
        }
        by_month
    }

    fn names() -> HashMap<String, String> {
        HashMap::from([
            ("food".to_string(), "Food".to_string()),
            ("travel".to_string(), "Travel".to_string()),
        ])
    }

    /// Twelve months of `usual` spending in `category`, from 2025-01 to 2025-12.
    fn usual_year(category: &str, usual: f64) -> Vec<(String, String, f64)> {
        (1..=12)
            .map(|m| (format!("2025-{m:02}"), category.to_string(), usual))
            .collect()
    }

    fn with(
        year: Vec<(String, String, f64)>,
        extra: &[(&str, &str, f64)],
    ) -> BTreeMap<String, HashMap<String, f64>> {
        let mut values: Vec<(&str, &str, f64)> = year
            .iter()
            .map(|(m, c, v)| (m.as_str(), c.as_str(), *v))
            .collect();
        values.extend_from_slice(extra);
        months(&values)
    }

    #[test]
    fn a_complete_month_above_one_and_a_half_times_its_median_alerts() {
        let settings = UnusualSpendingSettings::default();
        let data = with(usual_year("food", 400.0), &[("2026-01", "food", 700.0)]);
        let alerts = unusual_spending_alerts(&data, &names(), day(2026, 2, 10), &settings, "EUR");
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].month.as_deref(), Some("2026-01"));
        assert_eq!(alerts[0].figure, 700.0);
        assert_eq!(alerts[0].reference, Some(400.0));
        assert_eq!(alerts[0].id, "unusual_spending:food:2026-01");
        // Exactly 1.5 times is not above it.
        let data = with(usual_year("food", 400.0), &[("2026-01", "food", 600.0)]);
        assert!(
            unusual_spending_alerts(&data, &names(), day(2026, 2, 10), &settings, "EUR").is_empty()
        );
    }

    #[test]
    fn the_month_in_progress_is_never_judged() {
        let settings = UnusualSpendingSettings::default();
        // February is incomplete on the 10th: its large spending is not looked at, and
        // January is ordinary.
        let data = with(
            usual_year("food", 400.0),
            &[("2026-01", "food", 410.0), ("2026-02", "food", 5_000.0)],
        );
        assert!(
            unusual_spending_alerts(&data, &names(), day(2026, 2, 10), &settings, "EUR").is_empty()
        );
    }

    #[test]
    fn a_category_without_enough_history_is_left_out() {
        let settings = UnusualSpendingSettings::default();
        // Five months with spending in the twelve before: not enough for a median.
        let mut values: Vec<(&str, &str, f64)> = vec![
            ("2025-08", "travel", 100.0),
            ("2025-09", "travel", 100.0),
            ("2025-10", "travel", 100.0),
            ("2025-11", "travel", 100.0),
            ("2025-12", "travel", 100.0),
        ];
        values.push(("2026-01", "travel", 900.0));
        let data = months(&values);
        assert!(
            unusual_spending_alerts(&data, &names(), day(2026, 2, 1), &settings, "EUR").is_empty()
        );
        // A sixth month is enough.
        values.push(("2025-07", "travel", 100.0));
        let data = months(&values);
        assert_eq!(
            unusual_spending_alerts(&data, &names(), day(2026, 2, 1), &settings, "EUR").len(),
            1
        );
        // A month older than the twelve does not count.
        let mut old = values.clone();
        old.retain(|(m, _, _)| *m != "2025-07");
        old.push(("2024-12", "travel", 100.0));
        assert!(unusual_spending_alerts(
            &months(&old),
            &names(),
            day(2026, 2, 1),
            &settings,
            "EUR"
        )
        .is_empty());
    }

    #[test]
    fn a_small_excess_and_an_unknown_category_stay_quiet() {
        let settings = UnusualSpendingSettings::default();
        // 2.5 times a 20 € median, but only 30 € above it.
        let data = with(usual_year("food", 20.0), &[("2026-01", "food", 50.0)]);
        assert!(
            unusual_spending_alerts(&data, &names(), day(2026, 2, 1), &settings, "EUR").is_empty()
        );
        let data = with(usual_year("other", 400.0), &[("2026-01", "other", 4_000.0)]);
        assert!(
            unusual_spending_alerts(&data, &names(), day(2026, 2, 1), &settings, "EUR").is_empty()
        );
        // A lower ratio set by the user catches a smaller rise.
        let data = with(usual_year("food", 400.0), &[("2026-01", "food", 520.0)]);
        let lower = UnusualSpendingSettings {
            ratio: 1.2,
            ..settings
        };
        assert_eq!(
            unusual_spending_alerts(&data, &names(), day(2026, 2, 1), &lower, "EUR").len(),
            1
        );
    }

    // ------------------------------- large debit -------------------------------

    fn debit(id: &str, day: NaiveDate, amount: f64) -> Debit {
        Debit {
            activity_id: id.into(),
            account_id: "acc".into(),
            account_name: "Current account".into(),
            day,
            amount,
            currency: "EUR".into(),
            label: Some("  Label  ".into()),
        }
    }

    /// 30 debits from 10 to 100 over the year before 2026-03-01.
    fn history() -> Vec<Debit> {
        (0..30)
            .map(|i| {
                debit(
                    &format!("h{i}"),
                    day(2025, 6, 1) + Duration::days(i * 7),
                    10.0 + 3.0 * i as f64,
                )
            })
            .collect()
    }

    #[test]
    fn a_recent_debit_above_three_times_the_usual_large_ones_alerts() {
        let today = day(2026, 3, 10);
        let usual = quantile(&history().iter().map(|d| d.amount).collect::<Vec<_>>(), 0.9).unwrap();
        let mut debits = history();
        debits.push(debit("big", day(2026, 3, 8), usual * 3.0 + 1.0));
        debits.push(debit("ok", day(2026, 3, 9), usual * 3.0 - 1.0));
        // Tomorrow's is not in the last seven days.
        debits.push(debit("later", day(2026, 3, 11), usual * 10.0));
        let alerts = large_debit_alerts(&debits, today, &LargeDebitSettings::default());
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].id, "large_debit:big");
        assert_eq!(alerts[0].detail.as_deref(), Some("Label"));
        assert_eq!(alerts[0].reference, Some(round2(usual)));
        assert_eq!(alerts[0].link, "/activities?account=acc&activity=big");
    }

    #[test]
    fn too_few_past_debits_give_no_usual_amount() {
        let today = day(2026, 3, 10);
        let mut debits: Vec<Debit> = history().into_iter().take(MIN_HISTORY_DEBITS - 1).collect();
        debits.push(debit("big", day(2026, 3, 8), 10_000.0));
        assert!(large_debit_alerts(&debits, today, &LargeDebitSettings::default()).is_empty());
    }

    // ------------------------------- goals, envelopes, concentration -------------------------------

    #[test]
    fn only_compromised_goals_alert() {
        let goals = vec![
            GoalState {
                goal_id: "g1".into(),
                title: "House".into(),
                compromised: true,
                past_due: false,
                projected_ratio: Some(0.62),
            },
            GoalState {
                goal_id: "g2".into(),
                title: "Car".into(),
                compromised: false,
                past_due: false,
                projected_ratio: Some(1.1),
            },
        ];
        let alerts = goal_alerts(&goals);
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].figure, 62.0);
        assert_eq!(alerts[0].link, "/goals/g1");
    }

    #[test]
    fn an_envelope_alerts_from_ninety_percent_and_warns_when_full() {
        let settings = EnvelopeSettings::default();
        let envelope = |used: f64| EnvelopeUse {
            limit_id: "l".into(),
            name: "Envelope".into(),
            year: 2026,
            limit: 1_000.0,
            used,
        };
        assert!(envelope_alerts(&[envelope(899.0)], &settings, "EUR").is_empty());
        let nearly = envelope_alerts(&[envelope(900.0)], &settings, "EUR");
        assert_eq!(nearly[0].severity, AlertSeverity::Info);
        assert_eq!(nearly[0].code, "nearly_full");
        let full = envelope_alerts(&[envelope(1_000.0)], &settings, "EUR");
        assert_eq!(full[0].severity, AlertSeverity::Warning);
        assert_eq!(full[0].code, "full");
    }

    #[test]
    fn a_line_above_twenty_percent_alerts() {
        let line = |id: &str, value: f64| Line {
            asset_id: id.into(),
            symbol: id.to_uppercase(),
            name: format!("Fund {id}"),
            value,
        };
        let lines = vec![line("a", 250.0), line("b", 200.0), line("c", 550.0)];
        let alerts = concentration_alerts(&lines, 1_000.0, &ConcentrationSettings::default());
        let ids: Vec<&str> = alerts.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, vec!["concentration:a", "concentration:c"]);
        assert_eq!(alerts[0].figure, 25.0);
        assert!(concentration_alerts(&lines, 0.0, &ConcentrationSettings::default()).is_empty());
    }

    // ------------------------------- stale accounts -------------------------------

    #[test]
    fn an_account_updated_monthly_then_silent_alerts() {
        let monthly: Vec<NaiveDate> = (0..12)
            .map(|m| month_start(day(2025, 1, 15), m) + Duration::days(14))
            .collect();
        // Last update 2025-12-15; on 2026-02-10 that is 57 days.
        let account = AccountUpdates {
            account_id: "acc".into(),
            name: "Savings".into(),
            days: monthly.clone(),
        };
        let alerts = stale_account_alerts(
            std::slice::from_ref(&account),
            day(2026, 2, 10),
            &StaleAccountSettings::default(),
        );
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].figure, 57.0);
        assert_eq!(alerts[0].date.as_deref(), Some("2025-12-15"));
        // 45 days or fewer: nothing yet.
        assert!(stale_account_alerts(
            &[account],
            day(2026, 1, 29),
            &StaleAccountSettings::default()
        )
        .is_empty());
        // An account updated now and then was never monthly.
        let sparse = AccountUpdates {
            account_id: "s".into(),
            name: "Rare".into(),
            days: monthly.into_iter().step_by(3).collect(),
        };
        assert!(
            stale_account_alerts(&[sparse], day(2026, 6, 1), &StaleAccountSettings::default())
                .is_empty()
        );
    }

    // ------------------------------- dismissals -------------------------------

    fn dismissed(id: &str, watch_value: f64) -> AlertDismissals {
        BTreeMap::from([(
            id.to_string(),
            AlertDismissal {
                watch_value,
                dismissed_at: Utc::now(),
            },
        )])
    }

    #[test]
    fn a_dismissed_alert_comes_back_when_its_figure_changes_materially() {
        let data = with(usual_year("food", 400.0), &[("2026-01", "food", 700.0)]);
        let alert = unusual_spending_alerts(
            &data,
            &names(),
            day(2026, 2, 10),
            &UnusualSpendingSettings::default(),
            "EUR",
        )
        .remove(0);
        // Seen at 700: an activity recategorized later moves it to 730, under 10 %.
        let mut moved = alert.clone();
        moved.watch_value = 730.0;
        let (shown, hidden) = split_dismissed(vec![moved], &dismissed(&alert.id, 700.0));
        assert!(shown.is_empty());
        assert_eq!(hidden.len(), 1);
        // At 800 it moved materially: shown again.
        let mut moved = alert.clone();
        moved.watch_value = 800.0;
        let (shown, hidden) = split_dismissed(vec![moved], &dismissed(&alert.id, 700.0));
        assert_eq!(shown.len(), 1);
        assert!(hidden.is_empty());
        // Another alert is not hidden by this dismissal.
        let mut other = alert.clone();
        other.id = "unusual_spending:food:2026-02".into();
        let (shown, _) = split_dismissed(vec![other], &dismissed(&alert.id, 700.0));
        assert_eq!(shown.len(), 1);
    }

    #[test]
    fn percentages_and_stale_accounts_have_their_own_material_change() {
        let mut alert = concentration_alerts(
            &[Line {
                asset_id: "a".into(),
                symbol: "A".into(),
                name: "A".into(),
                value: 30.0,
            }],
            100.0,
            &ConcentrationSettings::default(),
        )
        .remove(0);
        assert!(!material_change(&alert, 31.0));
        assert!(material_change(&alert, 32.0));
        alert.kind = AlertKind::StaleAccount;
        alert.unit = AlertUnit::Days;
        alert.watch_value = 739_000.0;
        // The gap grows every day; the last update it watches does not.
        assert!(!material_change(&alert, 739_000.0));
        assert!(material_change(&alert, 738_990.0));
    }

    #[test]
    fn alerts_sort_by_severity_then_check() {
        let mut alerts = goal_alerts(&[GoalState {
            goal_id: "g".into(),
            title: "G".into(),
            compromised: true,
            past_due: true,
            projected_ratio: None,
        }]);
        alerts.extend(concentration_alerts(
            &[Line {
                asset_id: "a".into(),
                symbol: "A".into(),
                name: "A".into(),
                value: 90.0,
            }],
            100.0,
            &ConcentrationSettings::default(),
        ));
        alerts.reverse();
        sort_alerts(&mut alerts);
        assert_eq!(alerts[0].kind, AlertKind::GoalCompromised);
        assert_eq!(alerts[0].code, "past_due");
        assert_eq!(alerts[1].kind, AlertKind::Concentration);
    }
}
