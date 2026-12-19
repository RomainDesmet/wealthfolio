use serde::{Deserialize, Serialize};

use crate::CalculationQuality;

/// Where a payment comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PassiveIncomeSource {
    /// The interest of a savings or cash account.
    Interest,
    /// A holding's dividend or distribution.
    Dividend,
}

/// How sure the payment is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PaymentStatus {
    /// Announced: the company declared the dividend (its ex-date is known, and its payment
    /// date when published), its ex-date has passed and the payment is on its way, or the
    /// payment is already in the activities with a date to come.
    Confirmed,
    /// Extrapolated from the past payments' rhythm and amounts.
    Estimated,
}

/// How often a source pays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PaymentCadence {
    Weekly,
    Monthly,
    Quarterly,
    SemiAnnual,
    Yearly,
}

/// One payment expected in the coming twelve months.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PassiveIncomePayment {
    /// "YYYY-MM-DD": when the money should land.
    pub date: String,
    /// False when only the ex-dividend date is known: `date` is then that date, and the
    /// payment follows it by a few days or weeks.
    pub date_is_payment: bool,
    pub source: PassiveIncomeSource,
    pub status: PaymentStatus,
    /// False when the date is announced but the amount is still the past payments'.
    pub amount_is_known: bool,
    pub cadence: Option<PaymentCadence>,
    pub account_id: String,
    pub account_name: String,
    /// The holding, for a dividend.
    pub asset_id: Option<String>,
    pub symbol: Option<String>,
    /// The holding's name, or the interest's label as the bank wrote it.
    pub label: String,
    /// In the base currency.
    pub amount: f64,
    /// In the currency it is paid in.
    pub native_amount: f64,
    pub native_currency: String,
    /// A dividend's ex-date, "YYYY-MM-DD", when it is known or estimated.
    pub ex_date: Option<String>,
    /// A dividend's amount per share, in `native_currency`.
    pub amount_per_share: Option<f64>,
    /// The quantity held today, that the dividend is counted on.
    pub quantity: Option<f64>,
    /// For estimated interest: the smallest and largest of the past payments it is read
    /// from, in the base currency.
    pub past_min: Option<f64>,
    pub past_max: Option<f64>,
    /// How many past payments the estimate is read from.
    pub past_payments: u32,
    /// For estimated interest: the amount is the latest payment's, not the usual one (a
    /// yearly or quarterly rhythm, whose past payments followed older balances and rates).
    pub amount_from_last: bool,
    /// The Treasury tab's recurring operation, for interest.
    pub recurrence_id: Option<String>,
}

/// One calendar month of the forecast, in the base currency.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PassiveIncomeMonth {
    /// "YYYY-MM"
    pub month: String,
    pub interest_confirmed: f64,
    pub interest_estimated: f64,
    pub dividends_confirmed: f64,
    pub dividends_estimated: f64,
    pub total: f64,
}

/// The passive income expected over the coming twelve months: the current month's
/// remaining days and the eleven months after it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PassiveIncomeForecast {
    pub base_currency: String,
    /// "YYYY-MM-DD": today; payments start the day after.
    pub start_date: String,
    /// "YYYY-MM-DD": the last day of the twelfth month.
    pub end_date: String,
    pub months: Vec<PassiveIncomeMonth>,
    /// Date order.
    pub payments: Vec<PassiveIncomePayment>,
    pub total: f64,
    pub interest_total: f64,
    pub dividends_total: f64,
    pub confirmed_total: f64,
    /// Interest activities of the last two years in the selected accounts: when there are
    /// some but no payment is expected, their rhythm was not regular enough.
    pub interest_history_count: u32,
    /// Holdings held today that a dividend history was looked up for.
    pub holdings_checked: u32,
    /// Holdings whose dividend history could not be read from the market data providers
    /// nor from the activities: their dividends, if any, are missing.
    pub dividend_lookups_failed: Vec<String>,
    pub calculation_quality: CalculationQuality,
}
