//! Dividend event data returned by market data providers.

/// A cash dividend event from a market data provider.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DividendEvent {
    pub amount: f64,
    pub date: i64, // unix seconds
}

/// The next cash dividend a provider knows of, once the company has announced it: its
/// ex-dividend date and, when published, its payment date (unix seconds, as
/// [`DividendEvent::date`]). Either may be a past one: the caller decides what is ahead.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DividendCalendar {
    pub ex_date: Option<i64>,
    pub payment_date: Option<i64>,
}
