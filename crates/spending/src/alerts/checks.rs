//! The alert checks, as pure functions of the figures the other screens already compute:
//! the service gathers those figures, these decide what deserves a look.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};

use super::model::{
    Alert, AlertDismissals, AlertKind, AlertSettings, AlertSeverity, AlertUnit,
    ConcentrationSettings, EnvelopeSettings, LargeDebitSettings, StaleAccountSettings,
    UnusualSpendingSettings,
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
/// An account silent for longer is most likely closed: it no longer alerts.
pub(crate) const STALE_CLOSED_DAYS: i64 = 365;
/// A dismissal whose alert has not been found for this long is forgotten.
pub(crate) const DISMISSAL_FORGET_DAYS: i64 = 90;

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
    let today = forecast.dates[0].as_str();

    for path in &forecast.accounts {
        let Some((name, level)) = accounts.get(path.account_id.as_str()) else {
            continue;
        };
        if *level == LiquidityLevel::Card {
            continue;
        }
        // Already under zero today: the forecast has no crossing day to give.
        if let Some(balance) = path
            .expected
            .first()
            .copied()
            .filter(|balance| balance.is_finite() && *balance < 0.0)
        {
            accounts_below_zero.insert(path.account_id.as_str());
            alerts.push(Alert {
                id: format!("{}:{}", AlertKind::LowBalance.as_str(), path.account_id),
                kind: AlertKind::LowBalance,
                severity: AlertSeverity::Error,
                code: "already_below".into(),
                subject: name.to_string(),
                subject_id: Some(path.account_id.clone()),
                figure: round2(balance),
                unit: AlertUnit::Amount,
                reference: Some(0.0),
                currency: Some(currency.to_string()),
                date: Some(today.to_string()),
                month: None,
                detail: None,
                link: "/?tab=treasury".into(),
                message: format!(
                    "The account {name} is already below zero: {} today.",
                    money(balance, currency)
                ),
                watch_value: round2(balance),
            });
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
    let floor = threshold.max(0.0);
    let an_account_is_already_flagged = everyday
        .account_ids
        .iter()
        .any(|id| accounts_below_zero.contains(id.as_str()));
    // Already under the floor today. Under zero only, an account already flagged says it.
    if start.is_finite() && start < floor && (threshold > 0.0 || !an_account_is_already_flagged) {
        let message = format!(
            "The everyday accounts ({subject}) are already below {}: {} today.",
            money(floor, currency),
            money(start, currency)
        );
        let mut alert = everyday_alert(
            AlertSeverity::Error,
            "already_below",
            today.to_string(),
            start,
            floor,
            message,
        );
        alert.figure = round2(start);
        alert.watch_value = round2(start);
        alerts.push(alert);
        return alerts;
    }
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
// Envelope ceilings: the versements ceilings of the envelopes page
// ----------------------------------------------------------------------------------------

/// One envelope's versements ceiling, as the envelopes page measures it. Amounts in
/// `currency` (euros). Balance ceilings (livrets) never come here: a full livret is normal.
#[derive(Debug, Clone)]
pub(crate) struct EnvelopeUse {
    pub account_id: String,
    pub name: String,
    pub ceiling: f64,
    /// Cumulative versements counted against the ceiling.
    pub used: f64,
    /// Room left; for a PEA, the smaller room of its own and of the PEA + PEA-PME ceiling.
    pub remaining: f64,
    /// A PEA whose room the shared PEA + PEA-PME ceiling limits: that ceiling and the
    /// versements counted against it.
    pub shared: Option<(f64, f64)>,
    pub currency: String,
}

/// The envelopes whose versements reach `settings.percent` of their ceiling (the shared
/// PEA + PEA-PME ceiling when it is the one that limits). Information only, full or not:
/// a full envelope is a fact, not a problem.
pub(crate) fn envelope_alerts(
    envelopes: &[EnvelopeUse],
    settings: &EnvelopeSettings,
) -> Vec<Alert> {
    envelopes
        .iter()
        .filter_map(|envelope| {
            let (ceiling, used, shared) = match envelope.shared {
                Some((ceiling, used)) => (ceiling, used, true),
                None => (envelope.ceiling, envelope.used, false),
            };
            if !(ceiling > 0.0 && used.is_finite() && envelope.remaining.is_finite()) {
                return None;
            }
            // Measured on the room left, which already takes the limiting ceiling.
            let percent = ((ceiling - envelope.remaining) / ceiling * 100.0).clamp(0.0, 100.0);
            if percent < settings.percent {
                return None;
            }
            let full = envelope.remaining <= 0.0;
            let code = match (shared, full) {
                (false, false) => "nearly_full",
                (false, true) => "full",
                (true, false) => "shared_nearly_full",
                (true, true) => "shared_full",
            };
            let currency = envelope.currency.as_str();
            Some(Alert {
                id: format!(
                    "{}:{}",
                    AlertKind::EnvelopeNearlyFull.as_str(),
                    envelope.account_id
                ),
                kind: AlertKind::EnvelopeNearlyFull,
                severity: AlertSeverity::Info,
                code: code.into(),
                subject: envelope.name.clone(),
                subject_id: Some(envelope.account_id.clone()),
                figure: round2(used),
                unit: AlertUnit::Amount,
                reference: Some(round2(ceiling)),
                currency: Some(currency.to_string()),
                date: None,
                month: None,
                detail: None,
                link: "/settings/envelopes".into(),
                message: format!(
                    "{}: {percent:.0}% of the {}versements ceiling is used ({} of {}; {} left).",
                    envelope.name,
                    if shared { "shared PEA + PEA-PME " } else { "" },
                    money(used, currency),
                    money(ceiling, currency),
                    money(envelope.remaining.max(0.0), currency)
                ),
                watch_value: round2(used),
            })
        })
        .collect()
}

// ----------------------------------------------------------------------------------------
// Concentration: the stocks and crypto-assets held directly
// ----------------------------------------------------------------------------------------

/// One invested line of the portfolio, in the base currency.
#[derive(Debug, Clone)]
pub(crate) struct Line {
    pub asset_id: String,
    pub symbol: String,
    pub name: String,
    pub value: f64,
    /// A stock or crypto-asset held directly. A fund or an ETF spreads over its content:
    /// it never counts as one concentrated line.
    pub direct: bool,
}

/// The lines held directly whose share of the invested value is above the threshold.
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
        .filter(|line| line.direct && line.value.is_finite() && line.value > 0.0)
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
        // Silent for more than a year: most likely closed, not forgotten.
        if gap <= settings.days as i64 || gap > STALE_CLOSED_DAYS {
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

/// Whether the alert's figure got materially worse since it was dismissed at `previous`.
/// A figure that improves, or moves a little, leaves the alert dismissed.
pub fn material_change(alert: &Alert, previous: f64) -> bool {
    let current = alert.watch_value;
    if alert.kind == AlertKind::StaleAccount {
        // The last update it watches: a newer one is a new silence.
        return (current - previous).abs() >= 0.5;
    }
    let worse = match alert.kind {
        // A balance or a projected share: lower is worse.
        AlertKind::LowBalance | AlertKind::GoalCompromised => previous - current,
        // An amount spent or used, a weight: higher is worse.
        _ => current - previous,
    };
    match alert.unit {
        AlertUnit::Amount => {
            worse > (previous.abs() * MATERIAL_AMOUNT_SHARE).max(MATERIAL_AMOUNT_FLOOR)
        }
        AlertUnit::Percent => worse >= MATERIAL_PERCENT_POINTS,
        AlertUnit::Days => worse >= 1.0,
    }
}

/// The alerts to show and the ones dismissed. A dismissed alert shows again when its
/// severity rises, its wording changes at the same severity (an envelope now full, a goal
/// now past due), or its figure gets materially worse.
pub fn split_dismissed(
    alerts: Vec<Alert>,
    dismissals: &AlertDismissals,
) -> (Vec<Alert>, Vec<Alert>) {
    alerts.into_iter().partition(|alert| {
        dismissals.get(&alert.id).is_none_or(|dismissal| {
            alert.severity > dismissal.severity
                || (alert.severity == dismissal.severity && alert.code != dismissal.code)
                || material_change(alert, dismissal.watch_value)
        })
    })
}

/// Forgets the dismissals of alerts not found for [`DISMISSAL_FORGET_DAYS`]. The
/// dismissals of a check turned off or that could not run wait, whatever their age.
pub(crate) fn prune_dismissals(
    dismissals: &mut AlertDismissals,
    alerts: &[Alert],
    settings: &AlertSettings,
    unavailable: &[AlertKind],
    now: DateTime<Utc>,
) {
    dismissals.retain(|id, dismissal| {
        if alerts.iter().any(|alert| &alert.id == id) {
            return true;
        }
        match AlertKind::of_id(id) {
            Some(kind) if settings.is_enabled(kind) && !unavailable.contains(&kind) => {
                now - dismissal.seen_at < Duration::days(DISMISSAL_FORGET_DAYS)
            }
            Some(_) => true,
            None => false,
        }
    });
}

/// Marks the dismissed alerts found by a computation as seen; at most once a day each, so
/// the settings are not written at every computation. Whether anything changed.
pub(crate) fn touch_seen(
    dismissals: &mut AlertDismissals,
    alerts: &[Alert],
    now: DateTime<Utc>,
) -> bool {
    let mut changed = false;
    for alert in alerts {
        if let Some(dismissal) = dismissals.get_mut(&alert.id) {
            if now - dismissal.seen_at >= Duration::days(1) {
                dismissal.seen_at = now;
                changed = true;
            }
        }
    }
    changed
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

    fn envelope(used: f64) -> EnvelopeUse {
        EnvelopeUse {
            account_id: "pea".into(),
            name: "PEA".into(),
            ceiling: 150_000.0,
            used,
            remaining: (150_000.0 - used).max(0.0),
            shared: None,
            currency: "EUR".into(),
        }
    }

    #[test]
    fn an_envelope_informs_from_ninety_percent_full_or_not() {
        let settings = EnvelopeSettings::default();
        assert!(envelope_alerts(&[envelope(134_000.0)], &settings).is_empty());
        let nearly = envelope_alerts(&[envelope(135_000.0)], &settings);
        assert_eq!(nearly[0].severity, AlertSeverity::Info);
        assert_eq!(nearly[0].code, "nearly_full");
        assert_eq!(nearly[0].id, "envelope_nearly_full:pea");
        assert_eq!(nearly[0].link, "/settings/envelopes");
        assert_eq!(nearly[0].reference, Some(150_000.0));
        assert_eq!(nearly[0].currency.as_deref(), Some("EUR"));
        // Full is information too: a full envelope is a fact, not a problem.
        let full = envelope_alerts(&[envelope(150_000.0)], &settings);
        assert_eq!(full[0].severity, AlertSeverity::Info);
        assert_eq!(full[0].code, "full");
    }

    #[test]
    fn a_pea_limited_by_the_shared_ceiling_reads_that_ceiling() {
        // 60 000 versed on the PEA, its own room is wide; but with the PEA-PME the
        // shared 225 000 has 15 000 left.
        let pea = EnvelopeUse {
            remaining: 15_000.0,
            shared: Some((225_000.0, 210_000.0)),
            ..envelope(60_000.0)
        };
        let alerts = envelope_alerts(&[pea], &EnvelopeSettings::default());
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].code, "shared_nearly_full");
        assert_eq!(alerts[0].figure, 210_000.0);
        assert_eq!(alerts[0].reference, Some(225_000.0));
    }

    #[test]
    fn a_line_above_twenty_percent_alerts() {
        let line = |id: &str, value: f64| Line {
            asset_id: id.into(),
            symbol: id.to_uppercase(),
            name: format!("Stock {id}"),
            value,
            direct: true,
        };
        let lines = vec![line("a", 250.0), line("b", 200.0), line("c", 550.0)];
        let alerts = concentration_alerts(&lines, 1_000.0, &ConcentrationSettings::default());
        let ids: Vec<&str> = alerts.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, vec!["concentration:a", "concentration:c"]);
        assert_eq!(alerts[0].figure, 25.0);
        assert!(concentration_alerts(&lines, 0.0, &ConcentrationSettings::default()).is_empty());
    }

    #[test]
    fn a_fund_is_never_a_concentrated_line() {
        // A single world ETF is the whole portfolio: no alert, it spreads over its content.
        let etf = Line {
            asset_id: "etf".into(),
            symbol: "CW8".into(),
            name: "World ETF".into(),
            value: 10_000.0,
            direct: false,
        };
        assert!(concentration_alerts(
            std::slice::from_ref(&etf),
            10_000.0,
            &ConcentrationSettings::default()
        )
        .is_empty());
        // Beside it, a stock held directly at 25 % still shows.
        let stock = Line {
            asset_id: "s".into(),
            symbol: "S".into(),
            name: "Stock".into(),
            value: 2_500.0,
            direct: true,
        };
        let alerts =
            concentration_alerts(&[etf, stock], 10_000.0, &ConcentrationSettings::default());
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].id, "concentration:s");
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

    #[test]
    fn an_account_silent_for_more_than_a_year_is_left_out() {
        let monthly: Vec<NaiveDate> = (0..12)
            .map(|m| month_start(day(2024, 1, 15), m) + Duration::days(14))
            .collect();
        // Last update 2024-12-15: 365 days on 2025-12-15, 366 the day after.
        let account = AccountUpdates {
            account_id: "closed".into(),
            name: "Old savings".into(),
            days: monthly,
        };
        let settings = StaleAccountSettings::default();
        assert_eq!(
            stale_account_alerts(std::slice::from_ref(&account), day(2025, 12, 15), &settings)
                .len(),
            1
        );
        assert!(stale_account_alerts(&[account], day(2025, 12, 16), &settings).is_empty());
    }

    // ------------------------------- dismissals -------------------------------

    fn dismissal(alert: &Alert, watch_value: f64) -> AlertDismissal {
        AlertDismissal {
            watch_value,
            severity: alert.severity,
            code: alert.code.clone(),
            dismissed_at: Utc::now(),
            seen_at: Utc::now(),
        }
    }

    fn dismissed(alert: &Alert, watch_value: f64) -> AlertDismissals {
        BTreeMap::from([(alert.id.clone(), dismissal(alert, watch_value))])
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
        let (shown, hidden) = split_dismissed(vec![moved], &dismissed(&alert, 700.0));
        assert!(shown.is_empty());
        assert_eq!(hidden.len(), 1);
        // At 800 it moved materially: shown again.
        let mut moved = alert.clone();
        moved.watch_value = 800.0;
        let (shown, hidden) = split_dismissed(vec![moved], &dismissed(&alert, 700.0));
        assert_eq!(shown.len(), 1);
        assert!(hidden.is_empty());
        // Another alert is not hidden by this dismissal.
        let mut other = alert.clone();
        other.id = "unusual_spending:food:2026-02".into();
        let (shown, _) = split_dismissed(vec![other], &dismissed(&alert, 700.0));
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
                direct: true,
            }],
            100.0,
            &ConcentrationSettings::default(),
        )
        .remove(0);
        // Seen at 29 or 28, now 30: one point is not material, two are.
        assert!(!material_change(&alert, 29.0));
        assert!(material_change(&alert, 28.0));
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
                direct: true,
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

    // ------------------------------- review fixes -------------------------------

    #[test]
    fn an_account_already_under_zero_alerts_as_an_error() {
        // Under zero from today on: the Treasury gives no crossing day.
        let expected = falling(-200.0, 5.0, 61);
        let report = report(
            vec![account("a", LiquidityLevel::Immediate)],
            vec![TreasuryAccountForecast {
                account_id: "a".into(),
                first_below_zero: None,
                expected,
            }],
            TreasuryForecastPath::default(),
            61,
        );
        let alerts = low_balance_alerts(&report, 0.0, 60);
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].severity, AlertSeverity::Error);
        assert_eq!(alerts[0].code, "already_below");
        assert_eq!(alerts[0].figure, -200.0);
        assert_eq!(alerts[0].date.as_deref(), Some("2026-03-01"));
    }

    #[test]
    fn the_everyday_accounts_already_under_the_threshold_alert_as_an_error() {
        let expected = vec![400.0; 61];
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
            61,
        );
        let alerts = low_balance_alerts(&report, 1_000.0, 60);
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].severity, AlertSeverity::Error);
        assert_eq!(alerts[0].code, "already_below");
        assert_eq!(alerts[0].id, "low_balance:everyday");
        assert_eq!(alerts[0].figure, 400.0);
        assert_eq!(alerts[0].reference, Some(1_000.0));
        // Above a lower threshold: nothing.
        assert!(low_balance_alerts(&report, 300.0, 60).is_empty());
    }

    #[test]
    fn a_dismissed_alert_comes_back_when_its_severity_rises_or_its_wording_changes() {
        let possibly = Alert {
            severity: AlertSeverity::Info,
            code: "possibly_below".into(),
            ..envelope_alerts(&[envelope(140_000.0)], &EnvelopeSettings::default()).remove(0)
        };
        let dismissals = dismissed(&possibly, possibly.watch_value);
        // Same figure, now a warning: shown again.
        let warning = Alert {
            severity: AlertSeverity::Warning,
            code: "below_threshold".into(),
            ..possibly.clone()
        };
        let (shown, _) = split_dismissed(vec![warning], &dismissals);
        assert_eq!(shown.len(), 1);
        // Same severity and figure, other wording: shown again.
        let nearly =
            envelope_alerts(&[envelope(149_000.0)], &EnvelopeSettings::default()).remove(0);
        let full = Alert {
            code: "full".into(),
            ..nearly.clone()
        };
        let (shown, _) = split_dismissed(vec![full], &dismissed(&nearly, nearly.watch_value));
        assert_eq!(shown.len(), 1);
        // Nothing changed: still dismissed.
        let (shown, hidden) = split_dismissed(
            vec![nearly.clone()],
            &dismissed(&nearly, nearly.watch_value),
        );
        assert!(shown.is_empty());
        assert_eq!(hidden.len(), 1);
    }

    #[test]
    fn only_a_figure_getting_worse_shows_a_dismissed_alert_again() {
        let expected = falling(1_000.0, 25.0, 61);
        let report = report(
            vec![account("a", LiquidityLevel::Immediate)],
            vec![TreasuryAccountForecast {
                account_id: "a".into(),
                first_below_zero: first_under(&expected, 0.0),
                expected,
            }],
            TreasuryForecastPath::default(),
            61,
        );
        let alert = low_balance_alerts(&report, 0.0, 60).remove(0);
        assert_eq!(alert.watch_value, -500.0);
        // The lowest balance slides a little each day: still dismissed.
        assert!(!material_change(&alert, -480.0));
        // It improves a lot: still dismissed.
        assert!(!material_change(&alert, -900.0));
        // It got worse by more than the threshold (10 %, at least 10): shown again.
        assert!(material_change(&alert, -440.0));
        // A spending amount: higher is worse, lower is not.
        let data = with(usual_year("food", 400.0), &[("2026-01", "food", 700.0)]);
        let spent = unusual_spending_alerts(
            &data,
            &names(),
            day(2026, 2, 10),
            &UnusualSpendingSettings::default(),
            "EUR",
        )
        .remove(0);
        assert!(material_change(&spent, 600.0));
        assert!(!material_change(&spent, 800.0));
    }

    #[test]
    fn dismissals_of_turned_off_unrun_or_briefly_absent_alerts_are_kept() {
        let now = Utc::now();
        let entry = |seen_days_ago: i64| AlertDismissal {
            watch_value: 1.0,
            severity: AlertSeverity::Info,
            code: "x".into(),
            dismissed_at: now - Duration::days(200),
            seen_at: now - Duration::days(seen_days_ago),
        };
        let mut dismissals = BTreeMap::from([
            ("concentration:recent".to_string(), entry(10)),
            ("concentration:gone".to_string(), entry(91)),
            ("stale_account:off".to_string(), entry(400)),
            ("large_debit:unrun".to_string(), entry(400)),
            ("unknown".to_string(), entry(1)),
        ]);
        let mut settings = AlertSettings::default();
        settings.stale_accounts.enabled = false;
        prune_dismissals(
            &mut dismissals,
            &[],
            &settings,
            &[AlertKind::LargeDebit],
            now,
        );
        let ids: Vec<&str> = dismissals.keys().map(String::as_str).collect();
        assert_eq!(
            ids,
            [
                "concentration:recent",
                "large_debit:unrun",
                "stale_account:off"
            ]
        );
        // A computation that finds an alert renews it, once a day at most.
        let mut alert = envelope(140_000.0);
        alert.account_id = "x".into();
        let found = envelope_alerts(&[alert], &EnvelopeSettings::default());
        let mut dismissals = BTreeMap::from([(found[0].id.clone(), entry(5))]);
        assert!(touch_seen(&mut dismissals, &found, now));
        assert!(!touch_seen(&mut dismissals, &found, now));
    }
}
