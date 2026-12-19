use serde::{Deserialize, Serialize};

/// The period and accounts of a treasury report.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TreasuryRequest {
    /// RFC3339 inclusive, as in `ReportRequest`: the first instant of the first local day.
    pub start_date: String,
    /// RFC3339 inclusive: the last instant of the last local day.
    pub end_date: String,
    /// Narrows the tracked spending accounts, as in the spending report; `None` keeps them all.
    #[serde(default)]
    pub account_ids: Option<Vec<String>>,
}

/// What moved the cash of the retained accounts, in the report currency.
///
/// `income`, `spending`, `saved` and `from_savings` are the spending report's figures for the
/// same accounts and period, computed by the same classification, exclusions and exchange
/// rates. The other fields explain the rest of the balance change, so that
///
/// `closing − opening = income − spending − excluded_spending − saved + from_savings
///                      + internal_transfers + other + pending + unexplained`
///
/// holds by construction.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TreasuryFlows {
    /// `PeriodSummary::income`.
    pub income: f64,
    /// `PeriodSummary::outflow`: spending net of refunds, excluded categories left out.
    pub spending: f64,
    /// Spending in the categories the Spending settings exclude: left out of the Spending
    /// figures on purpose, but the money left the accounts all the same.
    pub excluded_spending: f64,
    /// `PeriodSummary::saved`: transfers to accounts outside the spending set.
    pub saved: f64,
    /// `PeriodSummary::from_savings`: transfers back from those accounts.
    pub from_savings: f64,
    /// Signed net of the transfers between tracked spending accounts, neutral in Spending.
    /// Zero when both legs are retained and fall in the same window; otherwise the money that
    /// went to (negative) or came from (positive) a tracked account left out of the selection.
    pub internal_transfers: f64,
    /// Signed cash moved by posted activities that Spending leaves out, such as a credit that
    /// is neither a refund nor a bonus.
    pub other: f64,
    /// Signed: Spending counts activities that are not posted yet, the balance does not.
    /// Their counted amount, reversed, so the change still adds up.
    pub pending: f64,
    /// Signed balance change that no activity explains: an activity missing from the
    /// history, a balance set from a statement, or an exchange-rate move.
    pub unexplained: f64,
}

/// One calendar month of the period, clipped to the period's first and last days.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TreasuryMonth {
    /// "YYYY-MM"
    pub month: String,
    /// "YYYY-MM-DD", the first day of the month inside the period.
    pub start_date: String,
    /// "YYYY-MM-DD", the last day of the month inside the period.
    pub end_date: String,
    /// The balance at the end of the day before `start_date`.
    pub opening_balance: f64,
    /// The balance at the end of `end_date`.
    pub closing_balance: f64,
    pub flows: TreasuryFlows,
}

/// The income the debt ratio divides by and the reserve, today: the Treasury report's own
/// months and reserve, without the rest of the report.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TreasuryIncome {
    pub base_currency: String,
    #[serde(default)]
    pub calculation_quality: crate::CalculationQuality,
    /// The tracked spending accounts, in the settings' order.
    pub accounts: Vec<TreasuryIncomeAccount>,
    /// From the first of the month twelve months back to today's month, oldest first.
    pub months: Vec<TreasuryIncomeMonth>,
    /// Today's reserve, without its history.
    pub reserve: TreasuryReserve,
    /// [`TreasurySettings::debt_ratio_excluded_income`].
    pub excluded_income: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TreasuryIncomeAccount {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TreasuryIncomeMonth {
    /// "YYYY-MM"
    pub month: String,
    /// The Spending report's income, as the Treasury tab shows it.
    pub income: f64,
    /// `income` without the categories the debt ratio leaves out.
    pub counted_income: f64,
}

/// The retained accounts' balance at the end of a day.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TreasuryDailyBalance {
    /// "YYYY-MM-DD"
    pub date: String,
    pub balance: f64,
}

/// The cash balance of the retained spending accounts over a period, and its reconciliation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TreasuryReport {
    /// Currency of every amount. Amounts and balances are converted at the period's end, the
    /// spending report's convention, so a rate move never reads as an unexplained change.
    pub base_currency: String,
    #[serde(default)]
    pub calculation_quality: crate::CalculationQuality,
    /// The accounts the report covers: the requested ones among the tracked spending accounts.
    pub account_ids: Vec<String>,
    /// "YYYY-MM-DD", the period's first local day.
    pub start_date: String,
    /// "YYYY-MM-DD", the period's last local day.
    pub end_date: String,
    pub opening_balance: f64,
    pub closing_balance: f64,
    /// The whole period's flows; the months' flows add up to them.
    pub flows: TreasuryFlows,
    /// Oldest first.
    pub months: Vec<TreasuryMonth>,
    /// One point per day from `start_date` to `end_date`, or to today when the period runs on.
    pub daily_balances: Vec<TreasuryDailyBalance>,
    /// The retained accounts, in the settings' order, each with its own day-end balances.
    pub accounts: Vec<TreasuryAccount>,
    /// How many months of spending the cash covers, and how that moved.
    pub reserve: TreasuryReserve,
    /// Transfers between the user's own accounts with at least one leg retained, by month.
    pub transfers: Vec<TreasuryTransfer>,
    /// Every account a transfer reaches, retained or not.
    pub transfer_accounts: Vec<TreasuryCounterpart>,
    /// Interest, fees and taxes of the retained accounts, per calendar year the period
    /// touches and per account; accounts with none of them are left out.
    pub charges: Vec<TreasuryYearCharges>,
    /// The next weeks from today, whatever the period: recurring operations and drift.
    pub forecast: TreasuryForecast,
}

/// The balance of the retained accounts over the next weeks: a projection, with its range.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TreasuryForecast {
    /// "YYYY-MM-DD", today: the first day of `dates`.
    pub start_date: String,
    /// One per day, today first.
    pub dates: Vec<String>,
    /// The everyday accounts together (current accounts and cards; all the accounts when
    /// none is one), with the range.
    pub everyday: TreasuryForecastPath,
    /// Each account's expected path, to warn before one goes under zero.
    pub accounts: Vec<TreasuryAccountForecast>,
    /// Every rhythm found, dismissed ones included (flagged).
    pub recurrences: Vec<TreasuryRecurrence>,
    /// The expected occurrences of the rhythms not dismissed, soonest first.
    pub operations: Vec<TreasuryExpectedOperation>,
}

/// A projected balance, aligned with the forecast's `dates`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TreasuryForecastPath {
    pub account_ids: Vec<String>,
    /// Today's balance, plus the expected recurring operations, plus the median change of
    /// everything else over as many days in the past year.
    pub expected: Vec<f64>,
    /// The same with the 10th and 90th percentiles of those past changes: eight windows in
    /// ten of the past year stayed between `low` and `high`.
    pub low: Vec<f64>,
    pub high: Vec<f64>,
    /// False when the history is too short for a range (`low` and `high` then equal
    /// `expected`, which only carries the recurring operations).
    pub ranged: bool,
    /// The first day `low` is under zero, when today's balance is not.
    pub possibly_below_zero: Option<String>,
}

/// One account's expected path, aligned with the forecast's `dates`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TreasuryAccountForecast {
    pub account_id: String,
    pub expected: Vec<f64>,
    /// The first day the expected balance is under zero; never for a card or an account
    /// already under zero.
    pub first_below_zero: Option<String>,
}

/// An operation that comes back at a steady rhythm.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TreasuryRecurrence {
    /// Stable while the account, direction and label words stay the same.
    pub id: String,
    pub account_id: String,
    pub label: String,
    pub cadence: super::recurring::RecurrenceCadence,
    /// The median amount, signed, in the base currency.
    pub amount: f64,
}

/// One expected occurrence of a recurring operation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TreasuryExpectedOperation {
    pub date: String,
    pub recurrence_id: String,
    pub account_id: String,
    pub label: String,
    pub amount: f64,
}

/// How readily an account's cash can be spent.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum LiquidityLevel {
    /// A current account: spendable right away.
    Immediate,
    /// Savings that can be withdrawn at any time (a passbook account).
    Savings,
    /// Savings locked until a term or an event (a home savings plan).
    Locked,
    /// A credit card: its balance is owed, so it counts against the cash.
    Card,
}

/// A retained account and its balances.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TreasuryAccount {
    pub id: String,
    pub name: String,
    pub account_type: String,
    pub group: Option<String>,
    pub currency: String,
    pub level: LiquidityLevel,
    /// Whether `level` was set by the user rather than deduced from the account.
    pub level_is_set: bool,
    /// Day-end balances in the report currency, one per `TreasuryReport::daily_balances` day.
    pub balances: Vec<f64>,
    pub closing_balance: f64,
}

/// The cash divided by the average monthly spending, the Spending tab's own figure for the
/// same accounts.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TreasuryReserve {
    /// At the period's end; `None` when there is no spending to divide by.
    pub months_covered: Option<f64>,
    pub cash: f64,
    pub average_monthly_spending: f64,
    /// "YYYY-MM", the first and last complete months the average is taken over.
    pub average_from: Option<String>,
    pub average_to: Option<String>,
    /// One point per month of the period, at the month's end (or today), oldest first.
    pub history: Vec<TreasuryReservePoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TreasuryReservePoint {
    /// "YYYY-MM"
    pub month: String,
    /// "YYYY-MM-DD", the day the cash is taken.
    pub date: String,
    pub cash: f64,
    pub average_monthly_spending: f64,
    pub months_covered: Option<f64>,
}

/// The transfers from one account to another in a month, in the report currency.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TreasuryTransfer {
    /// "YYYY-MM"
    pub month: String,
    pub from_account_id: String,
    pub to_account_id: String,
    pub amount: f64,
    pub count: u32,
}

/// An account a transfer reaches.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TreasuryCounterpart {
    pub id: String,
    pub name: String,
    pub account_type: String,
    /// `None` for accounts that do not hold cash for spending (investments, crypto).
    pub level: Option<LiquidityLevel>,
    pub retained: bool,
}

/// One account's interest, fees and taxes over a calendar year, in the report currency.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TreasuryYearCharges {
    pub year: i32,
    pub account_id: String,
    /// Interest received (credit-card interest is a fee, not income).
    pub interest: f64,
    /// Interest over the average day-end balance of the year's days with a balance, up to
    /// today: as observed, not annualised; `None` without a positive average balance.
    pub effective_rate: Option<f64>,
    /// Fees and card interest paid.
    pub fees: f64,
    /// Taxes withheld.
    pub taxes: f64,
    /// Whether the year runs on past today.
    pub partial: bool,
}

/// The user's treasury choices, kept in the app settings.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TreasurySettings {
    /// Account id → level, where the deduction from the account was wrong.
    #[serde(default)]
    pub liquidity_levels: std::collections::BTreeMap<String, LiquidityLevel>,
    /// The balance under which a day counts as low, in the base currency; `None` counts
    /// only the days under zero.
    #[serde(default)]
    pub low_balance_threshold: Option<f64>,
    /// Recurring operations found wrongly, left out of the forecast.
    #[serde(default)]
    pub dismissed_recurrences: std::collections::BTreeSet<String>,
    /// Income categories left out of the income the debt ratio divides by (a loan paid out,
    /// health refunds…); `__uncategorized__` leaves out the income with no category. Empty:
    /// every income counts.
    #[serde(default)]
    pub debt_ratio_excluded_income: std::collections::BTreeSet<String>,
}

/// A change to the treasury settings; absent fields are kept.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TreasurySettingsUpdate {
    /// Account id → level; `None` returns the account to its deduced level.
    #[serde(default)]
    pub liquidity_levels: Option<std::collections::BTreeMap<String, Option<LiquidityLevel>>>,
    /// `Some(None)` clears the threshold.
    #[serde(default, deserialize_with = "present")]
    pub low_balance_threshold: Option<Option<f64>>,
    /// Recurring operations to leave out of the forecast, by id, added to those already
    /// left out: never a whole list, so a report showing only some accounts or only the
    /// rhythms still running cannot drop the others.
    #[serde(default)]
    pub dismiss_recurrences: Vec<String>,
    /// Recurring operations to take back into the forecast, by id.
    #[serde(default)]
    pub restore_recurrences: Vec<String>,
    /// Replaces the income categories left out of the debt ratio's income.
    #[serde(default)]
    pub debt_ratio_excluded_income: Option<std::collections::BTreeSet<String>>,
}

/// A field that is present, `null` included: `Some(None)` for `null`.
fn present<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}
