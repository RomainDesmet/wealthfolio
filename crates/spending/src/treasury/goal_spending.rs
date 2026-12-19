//! The emergency fund's monthly spending: the Treasury report's own reserve average, so
//! the goal and the Treasury tab's months of reserve divide by the same figure.

use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use chrono::{NaiveTime, TimeZone, Utc};
use wealthfolio_core::goals::{GoalSpendingSource, MonthlySpendingReference};
use wealthfolio_core::utils::time_utils::{parse_user_timezone_or_default, user_today};

use super::model::{TreasuryReport, TreasuryRequest};
use super::service::TreasuryService;

pub struct TreasuryGoalSpending {
    treasury: Arc<TreasuryService>,
    timezone: Arc<RwLock<String>>,
    base_currency: Arc<RwLock<String>>,
}

impl TreasuryGoalSpending {
    pub fn new(
        treasury: Arc<TreasuryService>,
        timezone: Arc<RwLock<String>>,
        base_currency: Arc<RwLock<String>>,
    ) -> Self {
        Self {
            treasury,
            timezone,
            base_currency,
        }
    }
}

/// Today's local day as the report's RFC3339 bounds: its first and last instants.
fn today_request(timezone: &str) -> TreasuryRequest {
    let tz = parse_user_timezone_or_default(timezone);
    let today = user_today(tz);
    let instant = |time: NaiveTime| {
        tz.from_local_datetime(&today.and_time(time))
            .earliest()
            .map(|local| local.with_timezone(&Utc))
            .unwrap_or_else(|| today.and_time(time).and_utc())
            .to_rfc3339()
    };
    TreasuryRequest {
        start_date: instant(NaiveTime::MIN),
        end_date: instant(NaiveTime::from_hms_opt(23, 59, 59).expect("a valid time")),
        account_ids: None,
    }
}

/// The reserve's average, `None` without a complete month of spending.
pub fn monthly_spending_from_report(report: &TreasuryReport) -> Option<MonthlySpendingReference> {
    let reserve = &report.reserve;
    (reserve.average_monthly_spending.is_finite() && reserve.average_monthly_spending > 0.0).then(
        || MonthlySpendingReference {
            average_monthly_spending: reserve.average_monthly_spending,
            average_from: reserve.average_from.clone(),
            average_to: reserve.average_to.clone(),
            currency: report.base_currency.clone(),
        },
    )
}

#[async_trait]
impl GoalSpendingSource for TreasuryGoalSpending {
    async fn monthly_spending(&self) -> wealthfolio_core::Result<Option<MonthlySpendingReference>> {
        let timezone = self
            .timezone
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let base_currency = self
            .base_currency
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let report = self
            .treasury
            .report(today_request(&timezone), &timezone, &base_currency)
            .await
            .map_err(|error| wealthfolio_core::Error::Unexpected(error.to_string()))?;
        Ok(monthly_spending_from_report(&report))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_request_covers_today_in_the_user_timezone() {
        let request = today_request("Europe/Paris");
        let start = chrono::DateTime::parse_from_rfc3339(&request.start_date).unwrap();
        let end = chrono::DateTime::parse_from_rfc3339(&request.end_date).unwrap();
        let first = wealthfolio_core::utils::time_utils::activity_date_in_user_timezone(
            start.with_timezone(&Utc),
            "Europe/Paris",
        );
        let last = wealthfolio_core::utils::time_utils::activity_date_in_user_timezone(
            end.with_timezone(&Utc),
            "Europe/Paris",
        );
        assert_eq!(first, last);
        assert_eq!(
            first,
            user_today(parse_user_timezone_or_default("Europe/Paris"))
        );
    }
}
