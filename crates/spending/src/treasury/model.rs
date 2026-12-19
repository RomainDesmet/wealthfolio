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
}
