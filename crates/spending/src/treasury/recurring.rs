//! Recurring operations — the salary, the rent, the subscriptions — told apart from the
//! rest of an account's history, and the balance they lead to over the next weeks.
//!
//! An operation recurs when the same account sees the same label (its merchant words) in
//! the same direction, for close amounts, at a steady weekly, monthly, quarterly,
//! half-yearly or yearly rhythm, and the rhythm has not stopped. Interest is the exception
//! to close amounts: it follows the balance and the rate, so its rhythm and label are
//! enough, and the bank may give it no label at all. The Income tab's coming interest
//! reads the same rhythms. Everything else is read from the past year: how the balance
//! moved, recurring operations aside, over every window of as many days as the forecast
//! looks ahead, which gives the projection its usual course and its uncertainty.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};

use super::model::{
    TreasuryAccountForecast, TreasuryExpectedOperation, TreasuryForecast, TreasuryForecastPath,
    TreasuryRecurrence,
};

use crate::cash_activities::service::refund_links::merchant_words;
use crate::recurring::{PaymentDirection, Subscription, SubscriptionStatus};

/// How often an operation comes back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RecurrenceCadence {
    Weekly,
    Monthly,
    Quarterly,
    SemiAnnual,
    Yearly,
}

impl RecurrenceCadence {
    /// The usual gap between two occurrences, in days.
    fn period_days(self) -> i64 {
        match self {
            Self::Weekly => 7,
            Self::Monthly => 30,
            Self::Quarterly => 91,
            Self::SemiAnnual => 182,
            Self::Yearly => 365,
        }
    }

    /// How far a gap may stray from the period and still count as on rhythm.
    fn tolerance_days(self) -> i64 {
        match self {
            Self::Weekly => 2,
            Self::Monthly => 6,
            Self::Quarterly => 10,
            Self::SemiAnnual => 15,
            Self::Yearly => 20,
        }
    }

    /// Fewer occurrences than this is a coincidence, not a rhythm.
    fn min_occurrences(self) -> usize {
        match self {
            Self::Weekly => 4,
            Self::Monthly | Self::Quarterly | Self::SemiAnnual => 3,
            Self::Yearly => 2,
        }
    }

    fn of_gap(days: i64) -> Option<Self> {
        [
            Self::Weekly,
            Self::Monthly,
            Self::Quarterly,
            Self::SemiAnnual,
            Self::Yearly,
        ]
        .into_iter()
        .find(|cadence| (days - cadence.period_days()).abs() <= cadence.tolerance_days())
    }
}

/// One posted cash movement of an account, in the base currency.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Movement {
    pub account_id: String,
    pub day: NaiveDate,
    /// Signed: positive into the account.
    pub amount: f64,
    pub label: String,
    /// A transfer between two of the user's own accounts (to a passbook, a brokerage
    /// account and back): it can recur, but it is not part of how the money usually moves.
    pub own_transfer: bool,
    /// Interest earned or charged: its amount may drift from one time to the next.
    pub interest: bool,
    /// Its payee, when it has one: what the recurring payments screen decides about.
    pub payee_id: Option<String>,
}

/// A rhythm found in an account's movements.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Recurrence {
    /// Stable across reports while the account, direction and label stay the same.
    pub id: String,
    pub account_id: String,
    /// The latest occurrence's label, as the bank wrote it. Empty for interest the bank
    /// gave no label: the screens name it themselves, never with its type code.
    pub label: String,
    pub cadence: RecurrenceCadence,
    /// The median amount, signed.
    pub amount: f64,
    /// The next expected date, never before tomorrow (meaningless once stopped).
    pub next: NaiveDate,
    /// Still going: the last occurrence is at most one and a half periods old. A stopped
    /// rhythm (last year's rent, a former salary) is no longer expected, but its past
    /// occurrences were no more part of the usual course than a running one's.
    pub running: bool,
    /// The latest occurrence's payee, when it has one.
    pub payee_id: Option<String>,
    /// The day of the month a monthly or yearly operation keeps to.
    anchor_day: u32,
    /// What its movements share: direction and label words.
    inflow: bool,
    key: String,
}

/// The label to show for the next occurrences: the latest one's, without the year numbers
/// it carried ("INTERETS 2025" is next paid as "INTERETS"), which would read as the past.
pub(crate) fn shown_label(label: &str) -> String {
    let is_year = |word: &str| {
        word.len() == 4
            && word
                .parse::<u32>()
                .is_ok_and(|year| (1900..=2099).contains(&year))
    };
    let kept: Vec<&str> = label
        .split_whitespace()
        .filter(|word| !is_year(word))
        .collect();
    if kept.is_empty() {
        label.trim().to_string()
    } else {
        kept.join(" ")
    }
}

/// Month names and their short forms in the app's languages: a subscription labelled with
/// its month ("ABONNEMENT MARS") is one monthly operation, not twelve yearly ones.
const MONTH_WORDS: &[&str] = &[
    // fr
    "janvier",
    "fevrier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "aout",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "decembre",
    "décembre",
    "janv",
    "fevr",
    "févr",
    "juil",
    "fev",
    "fév",
    "avr",
    "aou",
    "aoû",
    "dec",
    "déc",
    // en
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
    "jan",
    "feb",
    "mar",
    "apr",
    "jun",
    "jul",
    "aug",
    "sep",
    "sept",
    "oct",
    "nov",
    // de
    "januar",
    "februar",
    "märz",
    "maerz",
    "juni",
    "juli",
    "oktober",
    "dezember",
    // es, it, pt
    "enero",
    "febrero",
    "marzo",
    "abril",
    "mayo",
    "junio",
    "julio",
    "agosto",
    "septiembre",
    "octubre",
    "noviembre",
    "diciembre",
    "gennaio",
    "febbraio",
    "aprile",
    "maggio",
    "giugno",
    "luglio",
    "settembre",
    "ottobre",
    "dicembre",
    "janeiro",
    "fevereiro",
    "março",
    "marco",
    "maio",
    "junho",
    "julho",
    "setembro",
    "outubro",
    "novembro",
    "dezembro",
];

/// The words that name what a label is about, sorted: no amount, date, month or
/// reference.
pub(crate) fn label_key(label: &str) -> Option<String> {
    let mut words: Vec<String> = merchant_words(Some(label))
        .into_iter()
        .filter(|word| !word.chars().any(|c| c.is_ascii_digit()))
        .filter(|word| !MONTH_WORDS.contains(&word.as_str()))
        .collect();
    if words.is_empty() {
        return None;
    }
    words.sort();
    Some(words.join(" "))
}

/// What groups interest the bank gave no label: no label key looks like it.
const UNLABELLED_INTEREST_KEY: &str = "#interest";

/// What a movement's occurrences share besides account and direction: its label words, or
/// for interest without any, its being interest. Another movement without a label has
/// nothing to tell it apart from the account's other unlabelled ones: never a rhythm.
fn group_key(movement: &Movement) -> Option<String> {
    label_key(&movement.label).or_else(|| {
        movement
            .interest
            .then(|| UNLABELLED_INTEREST_KEY.to_string())
    })
}

/// FNV-1a, so an id survives restarts and versions (the standard hasher does not promise to).
fn stable_id(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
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

/// `day`'s month moved by `months`, on `anchor` or the month's last day when shorter.
fn shift_months(day: NaiveDate, months: i32, anchor: u32) -> NaiveDate {
    let index = day.year() * 12 + day.month0() as i32 + months;
    let (year, month) = (index.div_euclid(12), index.rem_euclid(12) as u32 + 1);
    (1..=anchor)
        .rev()
        .find_map(|d| NaiveDate::from_ymd_opt(year, month, d))
        .unwrap_or(day)
}

impl Recurrence {
    /// The occurrence after `day`.
    fn after(&self, day: NaiveDate) -> NaiveDate {
        match self.cadence {
            RecurrenceCadence::Weekly => day + Duration::days(7),
            RecurrenceCadence::Monthly => shift_months(day, 1, self.anchor_day),
            RecurrenceCadence::Quarterly => shift_months(day, 3, self.anchor_day),
            RecurrenceCadence::SemiAnnual => shift_months(day, 6, self.anchor_day),
            RecurrenceCadence::Yearly => shift_months(day, 12, self.anchor_day),
        }
    }

    /// Whether `movement` is one of this rhythm's occurrences.
    pub fn matches(&self, movement: &Movement) -> bool {
        movement.account_id == self.account_id
            && (movement.amount > 0.0) == self.inflow
            && group_key(movement).as_deref() == Some(self.key.as_str())
    }

    /// The expected dates in `(today, until]`.
    pub fn schedule(&self, until: NaiveDate) -> Vec<NaiveDate> {
        let mut dates = Vec::new();
        let mut day = self.next;
        while day <= until {
            dates.push(day);
            day = self.after(day);
        }
        dates
    }
}

/// What the user decided in the recurring payments screen, by payee and direction, that
/// the forecast follows. A payee with an active subscription stays expected whatever an
/// older one of it says.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct PayeeDecisions {
    /// "Not a recurring payment": found wrongly, as a rhythm dismissed here is; its
    /// payments go back to the usual course.
    not_recurring: BTreeSet<(String, bool)>,
    /// Cancelled, or paused while it is: no longer expected, but its past occurrences
    /// stay out of the usual course, as a stopped rhythm's do.
    not_expected: BTreeSet<(String, bool)>,
}

impl PayeeDecisions {
    pub fn of(subscriptions: &[Subscription]) -> Self {
        let mut statuses: BTreeMap<(String, bool), Vec<SubscriptionStatus>> = BTreeMap::new();
        for subscription in subscriptions {
            statuses
                .entry((
                    subscription.payee_id.clone(),
                    subscription.direction == PaymentDirection::Inflow,
                ))
                .or_default()
                .push(subscription.status);
        }
        let mut decisions = Self::default();
        for (key, statuses) in statuses {
            if statuses.contains(&SubscriptionStatus::Active) {
                continue;
            }
            if statuses.iter().any(|s| {
                matches!(
                    s,
                    SubscriptionStatus::Paused | SubscriptionStatus::Cancelled
                )
            }) {
                decisions.not_expected.insert(key);
            } else if statuses.contains(&SubscriptionStatus::Dismissed) {
                decisions.not_recurring.insert(key);
            }
        }
        decisions
    }

    fn holds(set: &BTreeSet<(String, bool)>, recurrence: &Recurrence) -> bool {
        recurrence
            .payee_id
            .as_ref()
            .is_some_and(|payee| set.contains(&(payee.clone(), recurrence.inflow)))
    }

    fn not_recurring(&self, recurrence: &Recurrence) -> bool {
        Self::holds(&self.not_recurring, recurrence)
    }

    fn not_expected(&self, recurrence: &Recurrence) -> bool {
        Self::holds(&self.not_expected, recurrence)
    }
}

/// The rhythms in `movements` still running on `today`: a stopped one (a closed passbook,
/// a former salary) is no longer expected.
pub(crate) fn running_rhythms(movements: &[Movement], today: NaiveDate) -> Vec<Recurrence> {
    let mut found = rhythms(movements, today);
    found.retain(|recurrence| recurrence.running);
    found
}

/// Every rhythm in `movements`, running or stopped by `today`.
fn rhythms(movements: &[Movement], today: NaiveDate) -> Vec<Recurrence> {
    let mut groups: BTreeMap<(String, bool, String), Vec<&Movement>> = BTreeMap::new();
    for movement in movements {
        if movement.amount == 0.0 || movement.day > today {
            continue;
        }
        if let Some(key) = group_key(movement) {
            groups
                .entry((movement.account_id.clone(), movement.amount > 0.0, key))
                .or_default()
                .push(movement);
        }
    }
    let mut found = Vec::new();
    for ((account_id, inflow, key), mut group) in groups {
        group.sort_by_key(|movement| movement.day);
        if let Some(recurrence) = rhythm(&account_id, inflow, &key, &group, today) {
            found.push(recurrence);
        }
    }
    found.sort_by(|a, b| a.next.cmp(&b.next).then_with(|| a.id.cmp(&b.id)));
    found
}

/// The rhythm of one account's movements sharing a label and a direction, oldest first.
fn rhythm(
    account_id: &str,
    inflow: bool,
    key: &str,
    group: &[&Movement],
    today: NaiveDate,
) -> Option<Recurrence> {
    let last = group.last()?;
    let gaps: Vec<f64> = group
        .windows(2)
        .map(|pair| (pair[1].day - pair[0].day).num_days() as f64)
        .collect();
    if gaps.is_empty() {
        return None;
    }
    let cadence = RecurrenceCadence::of_gap(median(&mut gaps.clone()).round() as i64)?;
    if group.len() < cadence.min_occurrences() {
        return None;
    }
    // Three gaps out of four on rhythm: one skipped or doubled month is tolerated.
    let on_rhythm = gaps
        .iter()
        .filter(|gap| (**gap as i64 - cadence.period_days()).abs() <= cadence.tolerance_days())
        .count();
    if (on_rhythm as f64) < 0.75 * gaps.len() as f64 {
        return None;
    }
    // Close amounts: three out of four within a fifth of the median (sorts them). Interest
    // grows and shrinks with the balance and the rate: its rhythm is enough.
    let mut amounts: Vec<f64> = group.iter().map(|movement| movement.amount).collect();
    let typical = median(&mut amounts);
    let close = amounts
        .iter()
        .filter(|amount| (*amount - typical).abs() <= 0.2 * typical.abs())
        .count();
    let interest = group.iter().all(|movement| movement.interest);
    if !interest && (close as f64) < 0.75 * amounts.len() as f64 {
        return None;
    }
    // Stopped: no occurrence for more than one and a half periods.
    let silence = (today - last.day).num_days();
    let running = silence <= cadence.period_days() * 3 / 2 + cadence.tolerance_days();
    // The usual day of the month. A yearly one that changes month keeps to its latest
    // date: the median day means nothing for one paid on 31 December one year and on
    // 2 January the next.
    let changes_month = group
        .iter()
        .any(|movement| movement.day.month() != last.day.month());
    let anchor_day = if cadence == RecurrenceCadence::Yearly && changes_month {
        last.day.day()
    } else {
        let mut days: Vec<f64> = group
            .iter()
            .map(|movement| f64::from(movement.day.day()))
            .collect();
        median(&mut days).round() as u32
    };
    let mut recurrence = Recurrence {
        id: stable_id(&format!(
            "{account_id}|{}|{key}",
            if inflow { "in" } else { "out" }
        )),
        account_id: account_id.to_string(),
        label: shown_label(&last.label),
        cadence,
        amount: typical,
        next: last.day,
        running,
        payee_id: last.payee_id.clone(),
        anchor_day: anchor_day.max(1),
        inflow,
        key: key.to_string(),
    };
    let mut next = recurrence.after(last.day);
    // Later than the rhythm allows: skipped this time, expected at the next one.
    while running && next + Duration::days(cadence.tolerance_days()) < today {
        next = recurrence.after(next);
    }
    // A little late: still expected, from tomorrow.
    if next <= today {
        next = today + Duration::days(1);
    }
    recurrence.next = next;
    Some(recurrence)
}

/// How a balance moved over some days in the past, recurring operations left out.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Change {
    pub median: f64,
    /// The 10th percentile: one window in ten did worse.
    pub low: f64,
    /// The 90th percentile: one window in ten did better.
    pub high: f64,
}

/// The past the changes are read from, in days.
const HISTORY_DAYS: i64 = 365;
/// Fewer windows than this give no reliable percentile: the longer horizons are then
/// extrapolated from the longest reliable one.
const MIN_WINDOWS: usize = 30;

fn quantile(sorted: &[f64], q: f64) -> f64 {
    let position = q * (sorted.len() - 1) as f64;
    let (below, above) = (position.floor() as usize, position.ceil() as usize);
    sorted[below] + (sorted[above] - sorted[below]) * (position - below as f64)
}

/// For each horizon `h` in `0..=horizon` days, how the sum of `movements` changed over
/// every `h`-day window of the last year (from the first movement on): what the balance
/// did, recurring operations aside. Reading whole windows, not months, keeps an account
/// money only passes through (in on the 1st, out on the 3rd) at its true, narrow range.
/// `None` for every horizon when the history is too short for any; an account without
/// any movement has not moved.
pub(crate) fn past_changes(
    movements: &[&Movement],
    today: NaiveDate,
    horizon: i64,
) -> Option<Vec<Change>> {
    let Some(first) = movements.iter().map(|movement| movement.day).min() else {
        return Some(vec![Change::default(); horizon as usize + 1]);
    };
    let start = first.max(today - Duration::days(HISTORY_DAYS));
    let days = (today - start).num_days().max(0) as usize;
    // Balance change from the end of `start` to the end of each day after it.
    let mut cumulative = vec![0.0; days + 1];
    for movement in movements {
        let offset = (movement.day - start).num_days();
        if offset > 0 && offset as usize <= days {
            cumulative[offset as usize] += movement.amount;
        }
    }
    for i in 1..=days {
        cumulative[i] += cumulative[i - 1];
    }
    let mut changes = vec![Change::default()];
    let mut reliable: Option<(usize, Change)> = None;
    for h in 1..=horizon as usize {
        let windows = (days + 1).saturating_sub(h);
        let change = if windows >= MIN_WINDOWS {
            let mut values: Vec<f64> = (0..windows)
                .map(|i| cumulative[i + h] - cumulative[i])
                .collect();
            values.sort_by(|a, b| a.total_cmp(b));
            let change = Change {
                median: quantile(&values, 0.5),
                low: quantile(&values, 0.1),
                high: quantile(&values, 0.9),
            };
            reliable = Some((h, change));
            change
        } else {
            let (h0, base) = reliable?;
            let (time, width) = (h as f64 / h0 as f64, (h as f64 / h0 as f64).sqrt());
            let median = base.median * time;
            Change {
                median,
                low: median + (base.low - base.median) * width,
                high: median + (base.high - base.median) * width,
            }
        };
        changes.push(change);
    }
    Some(changes)
}

/// An account's balance today, and whether it is a card (owed money, below zero by
/// nature) and everyday money (a current account or a card).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StartingBalance {
    pub account_id: String,
    pub balance: f64,
    pub is_card: bool,
    pub is_everyday: bool,
}

/// How far the projection goes, in days.
pub(crate) const HORIZON_DAYS: i64 = 90;

/// The balance over the next [`HORIZON_DAYS`]: today's balance, plus the expected
/// recurring operations not dismissed, plus how the rest usually moved over as many days
/// in the past year (the median), with the range eight windows in ten stayed in. Drawn
/// for the everyday accounts together (all the accounts when none is everyday money), and
/// as an expected path for each account, to warn before one goes under zero.
pub(crate) fn project(
    movements: &[Movement],
    balances: &[StartingBalance],
    dismissed: &BTreeSet<String>,
    decisions: &PayeeDecisions,
    today: NaiveDate,
) -> TreasuryForecast {
    let until = today + Duration::days(HORIZON_DAYS);
    let all = rhythms(movements, today);
    let recurrences: Vec<&Recurrence> = all.iter().filter(|r| r.running).collect();
    let found_wrongly = |recurrence: &Recurrence| {
        dismissed.contains(&recurrence.id) || decisions.not_recurring(recurrence)
    };
    let active: Vec<&Recurrence> = recurrences
        .iter()
        .copied()
        .filter(|recurrence| !found_wrongly(recurrence) && !decisions.not_expected(recurrence))
        .collect();
    // Out of the usual course: every rhythm, the running ones, which the path carries, as
    // the stopped ones, which no longer happen (a cancelled or paused one among them). Not
    // one found wrongly.
    let set_aside: Vec<&Recurrence> = all
        .iter()
        .filter(|recurrence| !found_wrongly(recurrence))
        .collect();
    let dates: Vec<NaiveDate> = today.iter_days().take_while(|day| *day <= until).collect();

    let mut operations: Vec<TreasuryExpectedOperation> = active
        .iter()
        .flat_map(|recurrence| {
            recurrence
                .schedule(until)
                .into_iter()
                .map(|day| TreasuryExpectedOperation {
                    date: day.to_string(),
                    recurrence_id: recurrence.id.clone(),
                    account_id: recurrence.account_id.clone(),
                    label: recurrence.label.clone(),
                    amount: recurrence.amount,
                })
        })
        .collect();
    operations.sort_by(|a, b| {
        a.date
            .cmp(&b.date)
            .then_with(|| a.amount.total_cmp(&b.amount))
            .then_with(|| a.recurrence_id.cmp(&b.recurrence_id))
    });

    // What the range is read from: neither the rhythms set aside above, nor the moves
    // between the user's own accounts, saved and taken back at will.
    let others: Vec<&Movement> = movements
        .iter()
        .filter(|movement| movement.day <= today && !movement.own_transfer)
        .filter(|movement| {
            !set_aside
                .iter()
                .any(|recurrence| recurrence.matches(movement))
        })
        .collect();
    // The path of a set of accounts: expected balance, and the range when there is one.
    let path = |ids: &[&str]| {
        let start: f64 = balances
            .iter()
            .filter(|b| ids.contains(&b.account_id.as_str()))
            .map(|b| b.balance)
            .sum();
        let own: Vec<&Movement> = others
            .iter()
            .copied()
            .filter(|movement| ids.contains(&movement.account_id.as_str()))
            .collect();
        let changes = past_changes(&own, today, HORIZON_DAYS);
        let mut scheduled = 0.0;
        let mut expected = Vec::with_capacity(dates.len());
        let mut low = Vec::with_capacity(dates.len());
        let mut high = Vec::with_capacity(dates.len());
        for (h, day) in dates.iter().enumerate() {
            let date = day.to_string();
            scheduled += operations
                .iter()
                .filter(|o| o.date == date && ids.contains(&o.account_id.as_str()))
                .map(|o| o.amount)
                .sum::<f64>();
            let change = changes.as_ref().map(|c| c[h]).unwrap_or_default();
            let base = start + scheduled;
            expected.push(base + change.median);
            low.push(base + change.low);
            high.push(base + change.high);
        }
        (start, expected, low, high, changes.is_some())
    };
    let first_under = |start: f64, values: &[f64]| {
        (start >= 0.0)
            .then(|| values.iter().position(|value| *value < 0.0))
            .flatten()
            .map(|i| dates[i].to_string())
    };

    let everyday: Vec<&str> = match balances.iter().filter(|b| b.is_everyday).count() {
        0 => balances.iter().map(|b| b.account_id.as_str()).collect(),
        _ => balances
            .iter()
            .filter(|b| b.is_everyday)
            .map(|b| b.account_id.as_str())
            .collect(),
    };
    let (start, expected, low, high, ranged) = path(&everyday);
    let everyday_path = TreasuryForecastPath {
        account_ids: everyday.iter().map(|id| id.to_string()).collect(),
        possibly_below_zero: ranged.then(|| first_under(start, &low)).flatten(),
        expected,
        low,
        high,
        ranged,
    };

    let accounts = balances
        .iter()
        .map(|account| {
            let (start, expected, ..) = path(&[account.account_id.as_str()]);
            TreasuryAccountForecast {
                account_id: account.account_id.clone(),
                // A card owes money by nature: no warning.
                first_below_zero: (!account.is_card)
                    .then(|| first_under(start, &expected))
                    .flatten(),
                expected,
            }
        })
        .collect();

    TreasuryForecast {
        start_date: today.to_string(),
        dates: dates.iter().map(NaiveDate::to_string).collect(),
        everyday: everyday_path,
        accounts,
        recurrences: recurrences
            .iter()
            .map(|recurrence| TreasuryRecurrence {
                id: recurrence.id.clone(),
                account_id: recurrence.account_id.clone(),
                label: recurrence.label.clone(),
                cadence: recurrence.cadence,
                amount: recurrence.amount,
            })
            .collect(),
        operations,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detect(movements: &[Movement], today: NaiveDate) -> Vec<Recurrence> {
        running_rhythms(movements, today)
    }

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn movement(account: &str, day: NaiveDate, amount: f64, label: &str) -> Movement {
        Movement {
            account_id: account.into(),
            day,
            amount,
            label: label.into(),
            own_transfer: false,
            interest: false,
            payee_id: None,
        }
    }

    fn interest(account: &str, day: NaiveDate, amount: f64, label: &str) -> Movement {
        Movement {
            interest: true,
            ..movement(account, day, amount, label)
        }
    }

    #[test]
    fn labels_keep_the_words_that_name_the_operation() {
        assert_eq!(
            label_key("PRLV SEPA Free Mobile FM12345 0612").as_deref(),
            Some("free mobile")
        );
        assert_eq!(
            label_key("VIR SALAIRE ACME 11/2026"),
            label_key("vir salaire acme 12/2026")
        );
        assert_eq!(label_key("CB 12/03 4521"), None);
        assert_eq!(shown_label("INTERETS 2025 LIVRET"), "INTERETS LIVRET");
        assert_eq!(shown_label("  ABONNEMENT 11/2026 "), "ABONNEMENT 11/2026");
        assert_eq!(shown_label("2025"), "2025");
        assert_eq!(
            label_key("PRLV ABONNEMENT GAZETTE MARS"),
            label_key("prlv abonnement gazette novembre")
        );
    }

    #[test]
    fn a_monthly_salary_and_rent_are_found_and_scheduled() {
        let mut movements = Vec::new();
        for (month, day) in [(7, 28), (8, 29), (9, 27), (10, 28), (11, 28)] {
            movements.push(movement(
                "current",
                date(2026, month, day),
                2500.0 + month as f64,
                "VIR SALAIRE ACME",
            ));
            movements.push(movement(
                "current",
                date(2026, month, 5),
                -800.0,
                "PRLV LOYER AGENCE",
            ));
        }
        // A one-off purchase is no rhythm.
        movements.push(movement(
            "current",
            date(2026, 9, 14),
            -60.0,
            "CB LIBRAIRIE",
        ));
        let found = detect(&movements, date(2026, 12, 2));
        assert_eq!(found.len(), 2);
        let rent = &found[0];
        assert_eq!(
            (rent.cadence, rent.amount),
            (RecurrenceCadence::Monthly, -800.0)
        );
        assert_eq!(rent.next, date(2026, 12, 5));
        assert_eq!(
            rent.schedule(date(2027, 2, 10)),
            vec![date(2026, 12, 5), date(2027, 1, 5), date(2027, 2, 5)]
        );
        let salary = &found[1];
        assert_eq!(salary.amount, 2509.0);
        assert_eq!(salary.next, date(2026, 12, 28));
        assert_eq!(salary.label, "VIR SALAIRE ACME");
        // The same rhythm keeps its id from one report to the next.
        let again = detect(&movements[..8], date(2026, 11, 1));
        assert_eq!(again.iter().find(|r| r.amount < 0.0).unwrap().id, rent.id);
    }

    #[test]
    fn weekly_and_yearly_rhythms_need_enough_occurrences() {
        let weekly: Vec<Movement> = (0..5)
            .map(|week| {
                movement(
                    "current",
                    date(2026, 11, 2) + Duration::days(7 * week),
                    -30.0,
                    "PANIER AMAP",
                )
            })
            .collect();
        let found = detect(&weekly, date(2026, 12, 3));
        assert_eq!(found[0].cadence, RecurrenceCadence::Weekly);
        assert_eq!(found[0].next, date(2026, 12, 7));
        assert!(detect(&weekly[..3], date(2026, 11, 17)).is_empty());

        let yearly = vec![
            movement("current", date(2025, 3, 15), -120.0, "ASSURANCE HABITATION"),
            movement("current", date(2026, 3, 14), -126.0, "ASSURANCE HABITATION"),
        ];
        let found = detect(&yearly, date(2026, 12, 1));
        assert_eq!(found[0].cadence, RecurrenceCadence::Yearly);
        assert_eq!(found[0].next, date(2027, 3, 15));
    }

    #[test]
    fn an_irregular_amount_rhythm_or_a_stopped_one_is_not_recurring() {
        let amounts: Vec<Movement> = [-20.0, -150.0, -45.0, -300.0]
            .iter()
            .enumerate()
            .map(|(i, amount)| {
                movement(
                    "current",
                    date(2026, 7 + i as u32, 10),
                    *amount,
                    "CB SUPERMARCHE",
                )
            })
            .collect();
        assert!(detect(&amounts, date(2026, 11, 1)).is_empty());

        let stopped: Vec<Movement> = (1..=4)
            .map(|month| movement("current", date(2026, month, 3), -9.99, "PRLV STREAMING"))
            .collect();
        assert_eq!(detect(&stopped, date(2026, 5, 20)).len(), 1);
        assert!(detect(&stopped, date(2026, 6, 20)).is_empty());
        // Stopped, but still a rhythm: not the same as no rhythm at all.
        let all = rhythms(&stopped, date(2026, 6, 20));
        assert_eq!(all.len(), 1);
        assert!(!all[0].running);
    }

    #[test]
    fn interest_recurs_on_its_rhythm_whatever_its_amount() {
        // A passbook's yearly interest, paid on 31 December one year and on 2 January the
        // next, nearly doubled by a larger balance and a higher rate.
        let yearly = vec![
            interest("passbook", date(2024, 12, 31), 150.0, "INTERETS 2024"),
            interest("passbook", date(2026, 1, 2), 290.0, "INTERETS 2025"),
        ];
        let found = detect(&yearly, date(2026, 12, 19));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].cadence, RecurrenceCadence::Yearly);
        assert_eq!(found[0].amount, 220.0);
        // Its latest date, a year on: not the middle of the month in between.
        assert_eq!(found[0].next, date(2027, 1, 2));
        // The same amounts as an ordinary operation are no rhythm.
        let ordinary: Vec<Movement> = yearly
            .iter()
            .map(|m| Movement {
                interest: false,
                ..m.clone()
            })
            .collect();
        assert!(detect(&ordinary, date(2026, 12, 19)).is_empty());

        // Paid on 2 January, then on 31 December: next on 31 December.
        let earlier = vec![
            interest("passbook", date(2025, 1, 2), 150.0, "INTERETS 2024"),
            interest("passbook", date(2025, 12, 31), 290.0, "INTERETS 2025"),
        ];
        assert_eq!(
            detect(&earlier, date(2026, 12, 19))[0].next,
            date(2026, 12, 31)
        );

        // Monthly interest that grows every month.
        let monthly: Vec<Movement> = (1..=6)
            .map(|month| {
                interest(
                    "savings",
                    date(2026, month, 28),
                    2.0 * f64::from(month),
                    "INTERETS CREDITEURS",
                )
            })
            .collect();
        let found = detect(&monthly, date(2026, 7, 1));
        assert_eq!(found[0].cadence, RecurrenceCadence::Monthly);
        assert_eq!(found[0].next, date(2026, 7, 28));
    }

    #[test]
    fn only_interest_recurs_without_a_label() {
        // The same deposit every month, the bank writing nothing: nothing tells it from the
        // account's other unlabelled deposits, so it is no rhythm and stays in the range.
        let deposits: Vec<Movement> = (6..=11)
            .map(|month| movement("current", date(2026, month, 2), 500.0, ""))
            .collect();
        assert!(detect(&deposits, date(2026, 12, 1)).is_empty());
        // Unlabelled interest is: named by no type code.
        let paid: Vec<Movement> = (6..=11)
            .map(|month| interest("savings", date(2026, month, 30), f64::from(month), " "))
            .collect();
        let found = detect(&paid, date(2026, 12, 1));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].label, "");
        assert!(found[0].matches(&paid[0]));
        assert!(!found[0].matches(&deposits[0]));
    }

    #[test]
    fn quarterly_and_half_yearly_rhythms_are_found() {
        let quarterly: Vec<Movement> = [(3, 31), (6, 30), (9, 30)]
            .iter()
            .map(|(month, day)| interest("term", date(2026, *month, *day), 40.0, "INTERETS"))
            .collect();
        let found = detect(&quarterly, date(2026, 12, 1));
        assert_eq!(found[0].cadence, RecurrenceCadence::Quarterly);
        assert_eq!(
            found[0].schedule(date(2027, 7, 1)),
            vec![date(2026, 12, 30), date(2027, 3, 30), date(2027, 6, 30)]
        );
        let half: Vec<Movement> = [date(2025, 4, 15), date(2025, 10, 15), date(2026, 4, 15)]
            .into_iter()
            .map(|day| movement("current", day, -180.0, "PRLV ASSURANCE HABITATION"))
            .collect();
        let found = detect(&half, date(2026, 6, 1));
        assert_eq!(found[0].cadence, RecurrenceCadence::SemiAnnual);
        assert_eq!(found[0].next, date(2026, 10, 15));
        // Twice is not enough for a half-yearly rhythm.
        assert!(detect(&half[1..], date(2026, 6, 1)).is_empty());
    }

    #[test]
    fn a_late_operation_is_expected_from_tomorrow_a_missed_one_next_time() {
        let late: Vec<Movement> = (8..=11)
            .map(|month| movement("current", date(2026, month, 3), -9.99, "PRLV STREAMING"))
            .collect();
        assert_eq!(detect(&late, date(2026, 12, 8))[0].next, date(2026, 12, 9));
        // The 3 December one never came: expected on 3 January.
        assert_eq!(detect(&late, date(2026, 12, 12))[0].next, date(2027, 1, 3));
    }

    fn daily(account: &str, from: NaiveDate, to: NaiveDate, amount: f64) -> Vec<Movement> {
        from.iter_days()
            .take_while(|day| *day <= to)
            .map(|day| movement(account, day, amount, "CB BOULANGERIE"))
            .collect()
    }

    #[test]
    fn past_changes_read_every_window_of_the_last_year() {
        let today = date(2026, 12, 1);
        let year = daily("current", date(2025, 6, 1), today, -10.0);
        let refs: Vec<&Movement> = year.iter().collect();
        let changes = past_changes(&refs, today, 90).unwrap();
        assert_eq!(changes.len(), 91);
        assert_eq!(changes[0], Change::default());
        let thirty = Change {
            median: -300.0,
            low: -300.0,
            high: -300.0,
        };
        assert_eq!(changes[30], thirty);

        // Forty days of history: reliable up to ten days, then extrapolated.
        let short = daily("current", today - Duration::days(39), today, -10.0);
        let refs: Vec<&Movement> = short.iter().collect();
        let changes = past_changes(&refs, today, 90).unwrap();
        assert_eq!(changes[10].median, -100.0);
        assert_eq!(changes[20].median, -200.0);

        // Too little history for any range; no movement at all is a still balance.
        let brief = daily("current", today - Duration::days(20), today, -10.0);
        let refs: Vec<&Movement> = brief.iter().collect();
        assert_eq!(past_changes(&refs, today, 90), None);
        assert_eq!(past_changes(&[], today, 90).unwrap()[90], Change::default());
    }

    #[test]
    fn an_account_money_only_passes_through_keeps_a_narrow_range() {
        // In on a month's last day, out on the next one's first: the month totals swing by
        // the whole amount, the balance moves for a single night.
        let today = date(2026, 12, 1);
        let mut movements = Vec::new();
        let mut month = date(2025, 11, 1);
        while month < today {
            let next = shift_months(month, 1, 1);
            movements.push(movement(
                "current",
                next - Duration::days(1),
                3000.0,
                "VIR A",
            ));
            movements.push(movement("current", next, -3000.0, "VIR B"));
            month = next;
        }
        let refs: Vec<&Movement> = movements.iter().filter(|m| m.day <= today).collect();
        let changes = past_changes(&refs, today, 90).unwrap();
        for change in &changes {
            assert_eq!(change.median, 0.0);
        }
        // One night a month: under one window in ten either way.
        assert_eq!((changes[45].low, changes[45].high), (0.0, 0.0));
    }

    #[test]
    fn months_keep_their_day_or_the_last_one() {
        assert_eq!(shift_months(date(2026, 1, 31), 1, 31), date(2026, 2, 28));
        assert_eq!(shift_months(date(2026, 2, 28), 1, 31), date(2026, 3, 31));
        assert_eq!(shift_months(date(2026, 12, 5), 1, 5), date(2027, 1, 5));
    }

    #[test]
    fn the_projection_adds_the_expected_operations_and_the_usual_course() {
        let today = date(2026, 12, 1);
        let mut movements = daily("current", date(2025, 12, 1), today, -10.0);
        for month in 1..=11 {
            movements.push(movement(
                "current",
                date(2026, month, 5),
                -800.0,
                "PRLV LOYER",
            ));
            movements.push(movement(
                "current",
                date(2026, month, 28),
                2000.0,
                "VIR SALAIRE",
            ));
        }
        let start =
            |account: &str, balance: f64, is_card: bool, is_everyday: bool| StartingBalance {
                account_id: account.into(),
                balance,
                is_card,
                is_everyday,
            };
        let balances = vec![
            start("current", 2000.0, false, true),
            start("passbook", 5000.0, false, false),
        ];
        let forecast = project(
            &movements,
            &balances,
            &Default::default(),
            &PayeeDecisions::default(),
            today,
        );
        assert_eq!(forecast.dates.len(), 91);
        assert_eq!(forecast.start_date, "2026-12-01");
        assert_eq!(forecast.operations.len(), 6);
        assert_eq!(forecast.operations[0].date, "2026-12-05");
        let everyday = &forecast.everyday;
        assert_eq!(everyday.account_ids, vec!["current".to_string()]);
        assert!(everyday.ranged);
        assert_eq!(everyday.expected[0], 2000.0);
        // Rent on the 5th, four days of bread.
        assert_eq!(everyday.expected[4], 2000.0 - 800.0 - 40.0);
        assert_eq!((everyday.low[4], everyday.high[4]), (1160.0, 1160.0));
        assert_eq!(everyday.possibly_below_zero, None);
        assert_eq!(forecast.accounts[0].expected, everyday.expected);
        assert_eq!(forecast.accounts[1].expected[90], 5000.0);

        // Dismissing the salary takes it out of the expected operations, back in the rest.
        let salary = forecast
            .recurrences
            .iter()
            .find(|r| r.amount > 0.0)
            .unwrap()
            .id
            .clone();
        let dismissed = [salary.clone()].into_iter().collect();
        let without = project(
            &movements,
            &balances,
            &dismissed,
            &PayeeDecisions::default(),
            today,
        );
        // Still listed, so it can be restored.
        assert!(without.recurrences.iter().any(|r| r.id == salary));
        assert_eq!(without.operations.len(), 3);
        assert!(without.everyday.high[60] > without.everyday.low[60]);

        let poor = vec![start("current", 100.0, false, true)];
        let alert = project(
            &movements,
            &poor,
            &Default::default(),
            &PayeeDecisions::default(),
            today,
        );
        assert_eq!(
            alert.accounts[0].first_below_zero.as_deref(),
            Some("2026-12-05")
        );
        assert_eq!(
            alert.everyday.possibly_below_zero.as_deref(),
            Some("2026-12-05")
        );
        let card = vec![start("current", 100.0, true, true)];
        let owed = project(
            &movements,
            &card,
            &Default::default(),
            &PayeeDecisions::default(),
            today,
        );
        assert_eq!(owed.accounts[0].first_below_zero, None);
    }

    #[test]
    fn moves_between_own_accounts_stay_out_of_the_range_but_can_recur() {
        let today = date(2026, 12, 1);
        let mut movements = daily("current", date(2025, 12, 1), today, -10.0);
        // Savings set aside whenever: large, irregular, between the user's own accounts.
        for (month, day, amount) in [(2, 3, -4000.0), (5, 20, 2500.0), (9, 9, -6000.0)] {
            movements.push(Movement {
                own_transfer: true,
                ..movement("current", date(2026, month, day), amount, "VIR VERS LIVRET")
            });
        }
        // A standing order to the passbook: recurring, so expected.
        for month in 1..=11 {
            movements.push(Movement {
                own_transfer: true,
                ..movement(
                    "current",
                    date(2026, month, 10),
                    -200.0,
                    "VIR PERMANENT EPARGNE",
                )
            });
        }
        let balances = vec![StartingBalance {
            account_id: "current".into(),
            balance: 2000.0,
            is_card: false,
            is_everyday: true,
        }];
        let forecast = project(
            &movements,
            &balances,
            &Default::default(),
            &PayeeDecisions::default(),
            today,
        );
        let everyday = &forecast.everyday;
        // The bread alone: −10 a day, no spread; then the standing order on the 10th.
        assert_eq!(
            (everyday.low[30], everyday.high[30]),
            (everyday.expected[30], everyday.expected[30])
        );
        assert_eq!(everyday.expected[30], 2000.0 - 300.0 - 200.0);
        assert_eq!(forecast.operations[0].label, "VIR PERMANENT EPARGNE");
        assert_eq!(forecast.operations[0].amount, -200.0);
    }

    #[test]
    fn the_recurring_payments_decisions_stop_or_return_a_payees_rhythm() {
        let today = date(2026, 12, 1);
        let mut movements = daily("current", date(2025, 12, 1), today, -10.0);
        let paid = |day: NaiveDate, amount: f64, label: &str, payee: &str| Movement {
            payee_id: Some(payee.into()),
            ..movement("current", day, amount, label)
        };
        for month in 1..=11 {
            movements.push(paid(date(2026, month, 5), -800.0, "PRLV LOYER", "landlord"));
            movements.push(paid(
                date(2026, month, 12),
                -15.0,
                "PRLV STREAMING",
                "stream",
            ));
            movements.push(paid(
                date(2026, month, 20),
                -30.0,
                "PRLV SALLE SPORT",
                "gym",
            ));
            movements.push(paid(
                date(2026, month, 28),
                2000.0,
                "VIR SALAIRE",
                "employer",
            ));
        }
        let balances = vec![StartingBalance {
            account_id: "current".into(),
            balance: 2000.0,
            is_card: false,
            is_everyday: true,
        }];
        let subscription = |payee: &str, direction: &str, status: &str| -> Subscription {
            serde_json::from_value(serde_json::json!({
                "id": format!("{payee}-{status}"), "payeeId": payee, "direction": direction,
                "currency": "EUR", "cadence": "monthly", "anchorDate": "2026-01-05",
                "expectedAmount": "10", "status": status,
                "createdAt": "2026-06-01T00:00:00Z", "updatedAt": "2026-06-01T00:00:00Z",
            }))
            .unwrap()
        };
        let labels = |forecast: &TreasuryForecast| {
            let mut labels: Vec<String> = forecast
                .operations
                .iter()
                .map(|o| o.label.clone())
                .collect();
            labels.sort();
            labels.dedup();
            labels
        };
        let none = project(
            &movements,
            &balances,
            &Default::default(),
            &PayeeDecisions::default(),
            today,
        );
        assert_eq!(
            labels(&none),
            [
                "PRLV LOYER",
                "PRLV SALLE SPORT",
                "PRLV STREAMING",
                "VIR SALAIRE"
            ]
        );
        assert_eq!(none.everyday.low[60], none.everyday.high[60]);

        let decisions = PayeeDecisions::of(&[
            subscription("stream", "outflow", "cancelled"),
            subscription("gym", "outflow", "paused"),
            // Not a recurring payment: no longer expected, back in the usual course.
            subscription("employer", "inflow", "dismissed"),
            // Another direction, or an active one beside an old decision, changes nothing.
            subscription("landlord", "inflow", "cancelled"),
            subscription("landlord", "outflow", "cancelled"),
            subscription("landlord", "outflow", "active"),
        ]);
        let decided = project(
            &movements,
            &balances,
            &Default::default(),
            &decisions,
            today,
        );
        assert_eq!(labels(&decided), ["PRLV LOYER"]);
        // Still found, so listed as before.
        assert_eq!(decided.recurrences.len(), none.recurrences.len());
        // The salary's payments now make the usual course vary; the cancelled and paused
        // ones stay out of it, as a stopped rhythm's do.
        assert!(decided.everyday.high[60] > decided.everyday.low[60]);
        let without_salary: Vec<Movement> = movements
            .iter()
            .filter(|m| m.payee_id.as_deref() != Some("employer"))
            .cloned()
            .collect();
        let only_stopped = PayeeDecisions::of(&[
            subscription("stream", "outflow", "cancelled"),
            subscription("gym", "outflow", "paused"),
        ]);
        let stopped = project(
            &without_salary,
            &balances,
            &Default::default(),
            &only_stopped,
            today,
        );
        assert_eq!(stopped.everyday.low[60], stopped.everyday.high[60]);
    }

    #[test]
    fn a_stopped_rhythm_leaves_the_usual_course_too() {
        // One rent until June, another since July: the old one must not weigh on the range
        // as if it still came on top of the new one.
        let today = date(2026, 12, 1);
        let mut movements = daily("current", date(2025, 12, 1), today, -10.0);
        for month in 1..=6 {
            movements.push(movement(
                "current",
                date(2026, month, 5),
                -800.0,
                "PRLV LOYER ANCIEN",
            ));
        }
        for month in 7..=11 {
            movements.push(movement(
                "current",
                date(2026, month, 5),
                -900.0,
                "PRLV LOYER NOUVEAU",
            ));
        }
        let balances = vec![StartingBalance {
            account_id: "current".into(),
            balance: 4000.0,
            is_card: false,
            is_everyday: true,
        }];
        let forecast = project(
            &movements,
            &balances,
            &Default::default(),
            &PayeeDecisions::default(),
            today,
        );
        assert_eq!(forecast.recurrences.len(), 1);
        let everyday = &forecast.everyday;
        assert_eq!(everyday.expected[30], 4000.0 - 300.0 - 900.0);
        assert_eq!((everyday.low[30], everyday.high[30]), (2800.0, 2800.0));
        assert_eq!(everyday.possibly_below_zero, None);
    }
}
