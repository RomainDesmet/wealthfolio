use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use anyhow::Result;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use rust_decimal::Decimal;
use wealthfolio_core::accounts::{
    account_supports_purpose, AccountPurpose, AccountRepositoryTrait,
};
use wealthfolio_core::activities::{Activity, ActivityRepositoryTrait};
use wealthfolio_core::fx::FxServiceTrait;
use wealthfolio_core::portfolio::valuation::{ValuationRepositoryTrait, ValuationStatus};
use wealthfolio_core::taxonomies::TaxonomyServiceTrait;
use wealthfolio_core::utils::time_utils::{
    activity_date_in_user_timezone, parse_user_timezone_or_default, user_today,
};

use super::model::{
    TreasuryDailyBalance, TreasuryFlows, TreasuryMonth, TreasuryReport, TreasuryRequest,
};
use crate::activity_allocations::{group_assignments, group_splits};
use crate::activity_assignments::ActivityTaxonomyAssignmentRepositoryTrait;
use crate::activity_classification::{
    activity_abs_amount, classify_activity_for_aggregation, decimal_to_f64, net_amount,
    neutral_transfer_groups, SpendingClassification,
};
use crate::activity_splits::ActivitySplitRepositoryTrait;
use crate::budget::service::category_meta;
use crate::category_exclusions::{excluded_spending_native, ExclusionIndex};
use crate::settings::SpendingSettingsService;
use crate::CalculationQuality;

const SPENDING_TAXONOMY: &str = "spending_categories";

/// The cash balance of the tracked spending accounts, explained month by month by the
/// spending report's own flows. Balances come from the portfolio engine's daily
/// valuations; activities explain them, and what they leave unexplained is reported
/// rather than hidden.
pub struct TreasuryService {
    activity_repo: Arc<dyn ActivityRepositoryTrait>,
    account_repo: Arc<dyn AccountRepositoryTrait>,
    assignment_repo: Arc<dyn ActivityTaxonomyAssignmentRepositoryTrait>,
    split_repo: Arc<dyn ActivitySplitRepositoryTrait>,
    settings: Arc<SpendingSettingsService>,
    taxonomy_service: Arc<dyn TaxonomyServiceTrait>,
    fx_service: Arc<dyn FxServiceTrait>,
    valuation_repo: Arc<dyn ValuationRepositoryTrait>,
}

impl TreasuryService {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        activity_repo: Arc<dyn ActivityRepositoryTrait>,
        account_repo: Arc<dyn AccountRepositoryTrait>,
        assignment_repo: Arc<dyn ActivityTaxonomyAssignmentRepositoryTrait>,
        split_repo: Arc<dyn ActivitySplitRepositoryTrait>,
        settings: Arc<SpendingSettingsService>,
        taxonomy_service: Arc<dyn TaxonomyServiceTrait>,
        fx_service: Arc<dyn FxServiceTrait>,
        valuation_repo: Arc<dyn ValuationRepositoryTrait>,
    ) -> Self {
        Self {
            activity_repo,
            account_repo,
            assignment_repo,
            split_repo,
            settings,
            taxonomy_service,
            fx_service,
            valuation_repo,
        }
    }

    /// The report for [start_date, end_date]. `timezone` (IANA name, may be empty) decides
    /// the local day of each activity, as the valuations and the spending report do;
    /// `base_currency` is the currency every amount is converted to, at the period's end.
    pub async fn report(
        &self,
        req: TreasuryRequest,
        timezone: &str,
        base_currency: &str,
    ) -> Result<TreasuryReport> {
        let start = DateTime::parse_from_rfc3339(&req.start_date)?.with_timezone(&Utc);
        let end = DateTime::parse_from_rfc3339(&req.end_date)?.with_timezone(&Utc);
        let first_day = activity_date_in_user_timezone(start, timezone);
        let last_day = activity_date_in_user_timezone(end, timezone).max(first_day);
        let windows = month_windows(first_day, last_day);
        let mut report = TreasuryReport {
            base_currency: base_currency.to_string(),
            calculation_quality: CalculationQuality::default(),
            account_ids: vec![],
            start_date: first_day.to_string(),
            end_date: last_day.to_string(),
            opening_balance: 0.0,
            closing_balance: 0.0,
            flows: TreasuryFlows::default(),
            months: vec![],
            daily_balances: vec![],
        };

        let settings = self.settings.get().await?;
        if !settings.enabled || settings.account_ids.is_empty() {
            return Ok(report);
        }
        let accounts = self
            .account_repo
            .list(None, Some(false), Some(&settings.account_ids))
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        let account_types: HashMap<String, String> = accounts
            .iter()
            .filter(|a| account_supports_purpose(&a.account_type, AccountPurpose::Spending))
            .map(|a| (a.id.clone(), a.account_type.clone()))
            .collect();
        let account_currencies: HashMap<&str, &str> = accounts
            .iter()
            .map(|a| (a.id.as_str(), a.currency.as_str()))
            .collect();
        // The settings' order, so the report lists accounts as the settings do.
        let spending_accounts: Vec<String> = settings
            .account_ids
            .iter()
            .filter(|id| account_types.contains_key(id.as_str()))
            .cloned()
            .collect();
        let retained: Vec<String> = spending_accounts
            .iter()
            .filter(|id| {
                req.account_ids
                    .as_ref()
                    .is_none_or(|requested| requested.contains(id))
            })
            .cloned()
            .collect();
        if retained.is_empty() {
            return Ok(report);
        }
        let retained_set: HashSet<&str> = retained.iter().map(String::as_str).collect();

        // Transfer pairing needs every spending account's history, as in the spending
        // report: a leg whose counterpart is out of the window is still internal.
        let activities = self
            .activity_repo
            .get_activities_by_account_ids(&spending_accounts)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        let context: Vec<&Activity> = activities.iter().collect();
        let neutral_groups = neutral_transfer_groups(
            &context,
            &account_types,
            self.activity_repo.as_ref(),
            self.account_repo.as_ref(),
        )?;
        let window: Vec<&Activity> = activities
            .iter()
            .filter(|a| {
                retained_set.contains(a.account_id.as_str())
                    && a.activity_date >= start
                    && a.activity_date <= end
            })
            .collect();
        let ids: Vec<String> = window.iter().map(|a| a.id.clone()).collect();
        let assignments = group_assignments(self.assignment_repo.list_for_activities(&ids).await?);
        let splits = group_splits(self.split_repo.list_for_activities(&ids).await?);
        let spending_categories = self
            .taxonomy_service
            .get_taxonomy(SPENDING_TAXONOMY)?
            .map(|t| t.categories)
            .unwrap_or_default();
        // The settings' exclusions only: a category selection narrows what the Spending
        // views show, never the money that left the accounts.
        let exclusions = ExclusionIndex::new(
            &settings.excluded_category_ids,
            &category_meta(&spending_categories),
        );

        let fx = self.fx_service.as_ref();
        // One rate per report, the spending report's convention, for flows and balances alike.
        let fx_as_of = end.date_naive();
        let mut quality = CalculationQuality::default();
        let mut month_sums = vec![FlowSums::default(); windows.len()];
        for activity in window {
            let Some(account_type) = account_types.get(&activity.account_id) else {
                continue;
            };
            let day = activity_date_in_user_timezone(activity.activity_date, timezone);
            let Some(index) = month_index(first_day, day).filter(|i| *i < windows.len()) else {
                continue;
            };
            let classification =
                classify_activity_for_aggregation(activity, account_type, &neutral_groups);
            let amount = activity_abs_amount(activity);
            let excluded = excluded_spending_native(
                &activity.id,
                SPENDING_TAXONOMY,
                classification.spending_amount(amount),
                &assignments,
                &splits,
                &exclusions,
            );
            let native = FlowSums::of_activity(
                classification,
                amount,
                excluded,
                net_amount(activity, &account_types),
                activity.is_posted(),
            );
            if native.is_zero() {
                continue;
            }
            match native.convert(fx, &activity.currency, base_currency, fx_as_of) {
                Some(converted) => month_sums[index].add(&converted),
                None => quality.record_missing(&activity.currency),
            }
        }

        let mut books = Vec::with_capacity(retained.len());
        for account_id in &retained {
            let days: Vec<(NaiveDate, Decimal)> = self
                .valuation_repo
                .get_daily_cash_balances(account_id, None, Some(last_day))
                .map_err(|e| anyhow::anyhow!(e.to_string()))?
                .into_iter()
                .filter(|cash| cash.value_status != ValuationStatus::Unavailable)
                .map(|cash| (cash.valuation_date, cash.cash_balance))
                .collect();
            let currency = account_currencies
                .get(account_id.as_str())
                .copied()
                .unwrap_or(base_currency);
            match crate::fx::convert(fx, Decimal::ONE, currency, base_currency, fx_as_of) {
                Some(rate) => books.push(BalanceBook { days, rate }),
                None if days.iter().any(|(_, cash)| !cash.is_zero()) => {
                    quality.record_missing(currency)
                }
                None => {}
            }
        }
        let balance_on = |day: NaiveDate| -> Decimal { books.iter().map(|b| b.on(day)).sum() };

        let mut totals = FlowSums::default();
        for ((from, to), sums) in windows.iter().zip(month_sums) {
            let opening = balance_on(*from - Duration::days(1));
            let closing = balance_on(*to);
            totals.add(&sums);
            report.months.push(TreasuryMonth {
                month: format!("{:04}-{:02}", from.year(), from.month()),
                start_date: from.to_string(),
                end_date: to.to_string(),
                opening_balance: decimal_to_f64(opening),
                closing_balance: decimal_to_f64(closing),
                flows: sums.finish(closing - opening),
            });
        }
        let opening = balance_on(first_day - Duration::days(1));
        let closing = balance_on(last_day);
        report.opening_balance = decimal_to_f64(opening);
        report.closing_balance = decimal_to_f64(closing);
        report.flows = totals.finish(closing - opening);

        let today = user_today(parse_user_timezone_or_default(timezone));
        let mut day = first_day;
        while day <= last_day.min(today) {
            report.daily_balances.push(TreasuryDailyBalance {
                date: day.to_string(),
                balance: decimal_to_f64(balance_on(day)),
            });
            day += Duration::days(1);
        }
        report.account_ids = retained;
        report.calculation_quality = quality;
        Ok(report)
    }
}

/// The calendar months from `first` to `last`, each clipped to them.
fn month_windows(first: NaiveDate, last: NaiveDate) -> Vec<(NaiveDate, NaiveDate)> {
    let mut windows = Vec::new();
    let mut from = first;
    while from <= last {
        let next_month = if from.month() == 12 {
            NaiveDate::from_ymd_opt(from.year() + 1, 1, 1)
        } else {
            NaiveDate::from_ymd_opt(from.year(), from.month() + 1, 1)
        };
        let Some(next_month) = next_month else {
            windows.push((from, last));
            break;
        };
        let to = (next_month - Duration::days(1)).min(last);
        windows.push((from, to));
        from = next_month;
    }
    windows
}

/// Which of `month_windows(first, _)` holds `day`.
fn month_index(first: NaiveDate, day: NaiveDate) -> Option<usize> {
    let months = (day.year() - first.year()) * 12 + day.month() as i32 - first.month() as i32;
    usize::try_from(months).ok()
}

/// One account's day-end cash, oldest first, and its rate to the report currency.
struct BalanceBook {
    days: Vec<(NaiveDate, Decimal)>,
    rate: Decimal,
}

impl BalanceBook {
    /// The cash at the end of `day`: the last valuation on or before it, zero before the
    /// account's history starts.
    fn on(&self, day: NaiveDate) -> Decimal {
        let after = self.days.partition_point(|(date, _)| *date <= day);
        after
            .checked_sub(1)
            .map(|i| self.days[i].1 * self.rate)
            .unwrap_or(Decimal::ZERO)
    }
}

/// `TreasuryFlows` while they are summed, exact, without `unexplained`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct FlowSums {
    income: Decimal,
    spending: Decimal,
    excluded_spending: Decimal,
    saved: Decimal,
    from_savings: Decimal,
    internal_transfers: Decimal,
    other: Decimal,
    pending: Decimal,
}

impl FlowSums {
    /// One activity's share of each flow, in its own currency. `cash` is its signed effect
    /// on the account's cash, as the portfolio engine books it; `excluded` the part of its
    /// spending allocated to excluded categories.
    fn of_activity(
        classification: SpendingClassification,
        amount: Decimal,
        excluded: Decimal,
        cash: Decimal,
        posted: bool,
    ) -> Self {
        let income = classification.income_amount(amount);
        let spending = classification.spending_amount(amount);
        let saved = classification.saving_amount(amount);
        let from_savings = classification.savings_withdrawal_amount(amount);
        let counted = income - spending - saved + from_savings;
        let mut sums = Self {
            income,
            spending: spending - excluded,
            excluded_spending: excluded,
            saved,
            from_savings,
            ..Self::default()
        };
        if !posted {
            // Counted by Spending, yet no cash has moved.
            sums.pending = -counted;
        } else if classification == SpendingClassification::InternalTransfer {
            sums.internal_transfers = cash;
        } else {
            sums.other = cash - counted;
        }
        sums
    }

    fn is_zero(&self) -> bool {
        *self == Self::default()
    }

    fn fields(&self) -> [Decimal; 8] {
        [
            self.income,
            self.spending,
            self.excluded_spending,
            self.saved,
            self.from_savings,
            self.internal_transfers,
            self.other,
            self.pending,
        ]
    }

    /// Every flow in `to`, or `None` when the pair has no rate.
    fn convert(
        &self,
        fx: &dyn FxServiceTrait,
        from: &str,
        to: &str,
        as_of: NaiveDate,
    ) -> Option<Self> {
        let mut converted = self.fields().into_iter().map(|amount| {
            if amount.is_zero() {
                Some(amount)
            } else {
                crate::fx::convert(fx, amount, from, to, as_of)
            }
        });
        let mut next = || converted.next().flatten();
        Some(Self {
            income: next()?,
            spending: next()?,
            excluded_spending: next()?,
            saved: next()?,
            from_savings: next()?,
            internal_transfers: next()?,
            other: next()?,
            pending: next()?,
        })
    }

    fn add(&mut self, other: &Self) {
        self.income += other.income;
        self.spending += other.spending;
        self.excluded_spending += other.excluded_spending;
        self.saved += other.saved;
        self.from_savings += other.from_savings;
        self.internal_transfers += other.internal_transfers;
        self.other += other.other;
        self.pending += other.pending;
    }

    /// The signed change these flows explain.
    fn explained(&self) -> Decimal {
        self.income - self.spending - self.excluded_spending - self.saved
            + self.from_savings
            + self.internal_transfers
            + self.other
            + self.pending
    }

    /// The flows of a balance change of `change`: what they leave over is `unexplained`.
    fn finish(self, change: Decimal) -> TreasuryFlows {
        TreasuryFlows {
            income: decimal_to_f64(self.income),
            spending: decimal_to_f64(self.spending),
            excluded_spending: decimal_to_f64(self.excluded_spending),
            saved: decimal_to_f64(self.saved),
            from_savings: decimal_to_f64(self.from_savings),
            internal_transfers: decimal_to_f64(self.internal_transfers),
            other: decimal_to_f64(self.other),
            pending: decimal_to_f64(self.pending),
            unexplained: decimal_to_f64(change - self.explained()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn dec(value: i64) -> Decimal {
        Decimal::new(value, 0)
    }

    #[test]
    fn month_windows_clip_the_first_and_last_months() {
        assert_eq!(
            month_windows(date(2025, 11, 20), date(2026, 2, 3)),
            vec![
                (date(2025, 11, 20), date(2025, 11, 30)),
                (date(2025, 12, 1), date(2025, 12, 31)),
                (date(2026, 1, 1), date(2026, 1, 31)),
                (date(2026, 2, 1), date(2026, 2, 3)),
            ]
        );
        assert_eq!(
            month_windows(date(2026, 3, 4), date(2026, 3, 10)),
            vec![(date(2026, 3, 4), date(2026, 3, 10))]
        );
        assert_eq!(month_index(date(2025, 11, 20), date(2026, 2, 1)), Some(3));
        assert_eq!(month_index(date(2025, 11, 20), date(2025, 10, 31)), None);
    }

    #[test]
    fn a_balance_carries_forward_and_is_zero_before_the_history() {
        let book = BalanceBook {
            days: vec![(date(2026, 1, 10), dec(100)), (date(2026, 1, 12), dec(70))],
            rate: dec(2),
        };
        assert_eq!(book.on(date(2026, 1, 9)), Decimal::ZERO);
        assert_eq!(book.on(date(2026, 1, 10)), dec(200));
        assert_eq!(book.on(date(2026, 1, 11)), dec(200));
        assert_eq!(book.on(date(2026, 2, 1)), dec(140));
    }

    #[test]
    fn excluded_spending_leaves_spending_but_not_the_balance() {
        let sums = FlowSums::of_activity(
            SpendingClassification::Expense,
            dec(100),
            dec(40),
            dec(-100),
            true,
        );
        assert_eq!(sums.spending, dec(60));
        assert_eq!(sums.excluded_spending, dec(40));
        assert_eq!(sums.other, Decimal::ZERO);
        assert_eq!(sums.explained(), dec(-100));
    }

    #[test]
    fn a_refund_lowers_spending() {
        let sums = FlowSums::of_activity(
            SpendingClassification::ExpenseRefund,
            dec(30),
            Decimal::ZERO,
            dec(30),
            true,
        );
        assert_eq!(sums.spending, dec(-30));
        assert_eq!(sums.other, Decimal::ZERO);
        assert_eq!(sums.explained(), dec(30));
    }

    #[test]
    fn transfers_land_in_saving_or_internal_transfers() {
        let saving = FlowSums::of_activity(
            SpendingClassification::Saving,
            dec(500),
            Decimal::ZERO,
            dec(-500),
            true,
        );
        assert_eq!((saving.saved, saving.other), (dec(500), Decimal::ZERO));
        let back = FlowSums::of_activity(
            SpendingClassification::FromSavings,
            dec(200),
            Decimal::ZERO,
            dec(200),
            true,
        );
        assert_eq!((back.from_savings, back.other), (dec(200), Decimal::ZERO));
        let internal = FlowSums::of_activity(
            SpendingClassification::InternalTransfer,
            dec(80),
            Decimal::ZERO,
            dec(-80),
            true,
        );
        assert_eq!(internal.internal_transfers, dec(-80));
        assert_eq!(internal.explained(), dec(-80));
    }

    #[test]
    fn cash_spending_ignores_lands_in_other_movements() {
        let credit = FlowSums::of_activity(
            SpendingClassification::Ignored,
            dec(15),
            Decimal::ZERO,
            dec(15),
            true,
        );
        assert_eq!(credit.other, dec(15));
        assert_eq!(credit.explained(), dec(15));
    }

    #[test]
    fn a_pending_expense_counts_in_spending_but_moves_no_cash() {
        let sums = FlowSums::of_activity(
            SpendingClassification::Expense,
            dec(50),
            Decimal::ZERO,
            Decimal::ZERO,
            false,
        );
        assert_eq!(sums.spending, dec(50));
        assert_eq!(sums.pending, dec(50));
        assert_eq!(sums.other, Decimal::ZERO);
        assert_eq!(sums.explained(), Decimal::ZERO);
    }

    #[test]
    fn what_the_flows_leave_over_is_unexplained() {
        let mut sums = FlowSums {
            income: dec(1000),
            spending: dec(300),
            ..FlowSums::default()
        };
        sums.add(&FlowSums {
            other: dec(-5),
            ..FlowSums::default()
        });
        let flows = sums.finish(dec(650));
        assert_eq!(flows.unexplained, -45.0);
        assert_eq!(sums.finish(dec(695)).unexplained, 0.0);
    }
}
