use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use anyhow::Result;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use rust_decimal::Decimal;
use wealthfolio_core::accounts::{
    account_supports_purpose, account_types, Account, AccountPurpose, AccountRepositoryTrait,
};
use wealthfolio_core::activities::{Activity, ActivityRepositoryTrait, TransferPairResolution};
use wealthfolio_core::fx::FxServiceTrait;
use wealthfolio_core::portfolio::valuation::{ValuationRepositoryTrait, ValuationStatus};
use wealthfolio_core::taxonomies::TaxonomyServiceTrait;
use wealthfolio_core::utils::time_utils::{
    activity_date_in_user_timezone, local_date_start_utc, parse_user_timezone_or_default,
    user_today,
};

use super::counted_income::{IncomeExclusions, INCOME_TAXONOMY};
use super::levels::deduce_level;
use super::model::{
    LiquidityLevel, TreasuryAccount, TreasuryCounterpart, TreasuryDailyBalance, TreasuryFlows,
    TreasuryForecast, TreasuryIncome, TreasuryIncomeAccount, TreasuryIncomeMonth, TreasuryMonth,
    TreasuryReport, TreasuryRequest, TreasuryReserve, TreasuryReservePoint, TreasurySettings,
    TreasurySettingsUpdate, TreasuryTransfer, TreasuryYearCharges,
};
use super::recurring::{self, Movement, PayeeDecisions, StartingBalance};
use crate::activity_allocations::{group_assignments, group_splits};
use crate::activity_assignments::ActivityTaxonomyAssignmentRepositoryTrait;
use crate::activity_classification::{
    activity_abs_amount, classify_activity_for_aggregation, decimal_to_f64, is_linked_transfer,
    net_amount, neutral_transfer_groups, SpendingClassification,
};
use crate::activity_splits::ActivitySplitRepositoryTrait;
use crate::budget::service::category_meta;
use crate::cash_activities::service::refund_links::bank_label;
use crate::category_exclusions::{excluded_spending_native, ExclusionIndex};
use crate::payees::{ActivityPayees, PayeeRepositoryTrait};
use crate::recurring::SubscriptionRepositoryTrait;
use crate::settings::{SpendingSettingsRepositoryTrait, SpendingSettingsService};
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
    settings_repo: Arc<dyn SpendingSettingsRepositoryTrait>,
    taxonomy_service: Arc<dyn TaxonomyServiceTrait>,
    fx_service: Arc<dyn FxServiceTrait>,
    valuation_repo: Arc<dyn ValuationRepositoryTrait>,
    payee_repo: Arc<dyn PayeeRepositoryTrait>,
    subscription_repo: Arc<dyn SubscriptionRepositoryTrait>,
    /// One settings change at a time: each reads, merges and writes the stored values.
    settings_lock: tokio::sync::Mutex<()>,
}

const SETTING_KEY_LIQUIDITY_LEVELS: &str = "treasury.liquidity_levels";
const SETTING_KEY_LOW_BALANCE_THRESHOLD: &str = "treasury.low_balance_threshold";
const SETTING_KEY_DISMISSED_RECURRENCES: &str = "treasury.dismissed_recurrences";
const SETTING_KEY_DEBT_RATIO_EXCLUDED_INCOME: &str = "treasury.debt_ratio_excluded_income";
/// The history the forecast looks for rhythms in: two years, so a yearly one shows twice.
const RECURRENCE_HISTORY_MONTHS: i32 = 25;
/// The reserve's average spans at most this many complete months.
const RESERVE_MONTHS: u32 = 12;

impl TreasuryService {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        activity_repo: Arc<dyn ActivityRepositoryTrait>,
        account_repo: Arc<dyn AccountRepositoryTrait>,
        assignment_repo: Arc<dyn ActivityTaxonomyAssignmentRepositoryTrait>,
        split_repo: Arc<dyn ActivitySplitRepositoryTrait>,
        settings: Arc<SpendingSettingsService>,
        settings_repo: Arc<dyn SpendingSettingsRepositoryTrait>,
        taxonomy_service: Arc<dyn TaxonomyServiceTrait>,
        fx_service: Arc<dyn FxServiceTrait>,
        valuation_repo: Arc<dyn ValuationRepositoryTrait>,
        payee_repo: Arc<dyn PayeeRepositoryTrait>,
        subscription_repo: Arc<dyn SubscriptionRepositoryTrait>,
    ) -> Self {
        Self {
            activity_repo,
            account_repo,
            assignment_repo,
            split_repo,
            settings,
            settings_repo,
            taxonomy_service,
            fx_service,
            valuation_repo,
            payee_repo,
            subscription_repo,
            settings_lock: tokio::sync::Mutex::new(()),
        }
    }

    /// The user's treasury choices; unreadable values fall back to their defaults.
    pub async fn settings(&self) -> Result<TreasurySettings> {
        let mut settings = TreasurySettings::default();
        if let Some(json) = self
            .settings_repo
            .get_setting(SETTING_KEY_LIQUIDITY_LEVELS)
            .await?
        {
            match serde_json::from_str(&json) {
                Ok(levels) => settings.liquidity_levels = levels,
                Err(error) => {
                    log::warn!("Ignoring unreadable {SETTING_KEY_LIQUIDITY_LEVELS}: {error}")
                }
            }
        }
        if let Some(json) = self
            .settings_repo
            .get_setting(SETTING_KEY_LOW_BALANCE_THRESHOLD)
            .await?
        {
            settings.low_balance_threshold = serde_json::from_str(&json).unwrap_or(None);
        }
        if let Some(json) = self
            .settings_repo
            .get_setting(SETTING_KEY_DISMISSED_RECURRENCES)
            .await?
        {
            match serde_json::from_str(&json) {
                Ok(dismissed) => settings.dismissed_recurrences = dismissed,
                Err(error) => {
                    log::warn!("Ignoring unreadable {SETTING_KEY_DISMISSED_RECURRENCES}: {error}")
                }
            }
        }
        if let Some(json) = self
            .settings_repo
            .get_setting(SETTING_KEY_DEBT_RATIO_EXCLUDED_INCOME)
            .await?
        {
            match serde_json::from_str(&json) {
                Ok(excluded) => settings.debt_ratio_excluded_income = excluded,
                Err(error) => log::warn!(
                    "Ignoring unreadable {SETTING_KEY_DEBT_RATIO_EXCLUDED_INCOME}: {error}"
                ),
            }
        }
        Ok(settings)
    }

    /// Applies `patch` and returns the settings it leaves.
    pub async fn update_settings(&self, patch: TreasurySettingsUpdate) -> Result<TreasurySettings> {
        let _one_at_a_time = self.settings_lock.lock().await;
        let mut settings = self.settings().await?;
        let mut values = Vec::new();
        if let Some(levels) = patch.liquidity_levels {
            for (account_id, level) in levels {
                match level {
                    Some(level) => settings.liquidity_levels.insert(account_id, level),
                    None => settings.liquidity_levels.remove(&account_id),
                };
            }
            values.push((
                SETTING_KEY_LIQUIDITY_LEVELS.to_string(),
                serde_json::to_string(&settings.liquidity_levels)?,
            ));
        }
        if let Some(threshold) = patch.low_balance_threshold {
            let threshold = threshold.filter(|value| value.is_finite());
            settings.low_balance_threshold = threshold;
            values.push((
                SETTING_KEY_LOW_BALANCE_THRESHOLD.to_string(),
                serde_json::to_string(&threshold)?,
            ));
        }
        if !patch.dismiss_recurrences.is_empty() || !patch.restore_recurrences.is_empty() {
            settings
                .dismissed_recurrences
                .extend(patch.dismiss_recurrences);
            for id in &patch.restore_recurrences {
                settings.dismissed_recurrences.remove(id);
            }
            values.push((
                SETTING_KEY_DISMISSED_RECURRENCES.to_string(),
                serde_json::to_string(&settings.dismissed_recurrences)?,
            ));
        }
        if let Some(excluded) = patch.debt_ratio_excluded_income {
            settings.debt_ratio_excluded_income = excluded;
            values.push((
                SETTING_KEY_DEBT_RATIO_EXCLUDED_INCOME.to_string(),
                serde_json::to_string(&settings.debt_ratio_excluded_income)?,
            ));
        }
        if !values.is_empty() {
            self.settings_repo.set_settings(values).await?;
        }
        Ok(settings)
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
        let today = user_today(parse_user_timezone_or_default(timezone));
        Ok(self
            .build(req, timezone, base_currency, today, Detail::Full)
            .await?
            .report)
    }

    /// The months from the first of the month twelve months before `today` to today, with
    /// the income the debt ratio counts, and the reserve on `today`: the report's own
    /// figures, without its daily balances, reserve history, transfers, charges or forecast.
    pub async fn income_and_reserve(
        &self,
        today: NaiveDate,
        timezone: &str,
        base_currency: &str,
    ) -> Result<TreasuryIncome> {
        let tz = parse_user_timezone_or_default(timezone);
        let first = add_months(month_start(today), -(RESERVE_MONTHS as i32));
        let start = local_date_start_utc(first, tz)?;
        let end = local_date_start_utc(today + Duration::days(1), tz)? - Duration::milliseconds(1);
        let built = self
            .build(
                TreasuryRequest {
                    start_date: start.to_rfc3339(),
                    end_date: end.to_rfc3339(),
                    account_ids: None,
                },
                timezone,
                base_currency,
                today,
                Detail::MonthsAndReserve,
            )
            .await?;
        let report = built.report;
        Ok(TreasuryIncome {
            base_currency: report.base_currency,
            calculation_quality: report.calculation_quality,
            accounts: report
                .accounts
                .into_iter()
                .map(|account| TreasuryIncomeAccount {
                    id: account.id,
                    name: account.name,
                })
                .collect(),
            months: report
                .months
                .iter()
                .zip(built.counted_income)
                .map(|(month, counted)| TreasuryIncomeMonth {
                    month: month.month.clone(),
                    income: month.flows.income,
                    counted_income: decimal_to_f64(counted),
                })
                .collect(),
            reserve: report.reserve,
            excluded_income: built.excluded_income.into_iter().collect(),
        })
    }

    async fn build(
        &self,
        req: TreasuryRequest,
        timezone: &str,
        base_currency: &str,
        today: NaiveDate,
        detail: Detail,
    ) -> Result<Built> {
        let full = detail == Detail::Full;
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
            accounts: vec![],
            reserve: TreasuryReserve::default(),
            transfers: vec![],
            transfer_accounts: vec![],
            charges: vec![],
            forecast: TreasuryForecast::default(),
        };

        let settings = self.settings.get().await?;
        if !settings.enabled || settings.account_ids.is_empty() {
            return Ok(Built::empty(report));
        }
        let treasury_settings = self.settings().await?;
        let accounts = self
            .account_repo
            .list(None, Some(false), Some(&settings.account_ids))
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        let account_types: HashMap<String, String> = accounts
            .iter()
            .filter(|a| account_supports_purpose(&a.account_type, AccountPurpose::Spending))
            .map(|a| (a.id.clone(), a.account_type.clone()))
            .collect();
        let account_by_id: HashMap<&str, &Account> =
            accounts.iter().map(|a| (a.id.as_str(), a)).collect();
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
            return Ok(Built::empty(report));
        }
        let retained_set: HashSet<&str> = retained.iter().map(String::as_str).collect();
        let level_of = |account: &Account| -> Option<LiquidityLevel> {
            treasury_settings
                .liquidity_levels
                .get(&account.id)
                .copied()
                .or_else(|| {
                    deduce_level(
                        &account.account_type,
                        account.group.as_deref(),
                        &account.name,
                    )
                })
        };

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
        // The retained accounts' activities with their local day, oldest history first.
        let dated: Vec<(&Activity, NaiveDate)> = activities
            .iter()
            .filter(|a| retained_set.contains(a.account_id.as_str()))
            .map(|a| (a, activity_date_in_user_timezone(a.activity_date, timezone)))
            .collect();
        let data_start = dated.iter().map(|(_, day)| *day).min();
        // The reserve's first point averages the twelve months before the period's first.
        let history_start = add_months(month_start(first_day), -(RESERVE_MONTHS as i32));
        let scanned: Vec<(&Activity, NaiveDate)> = dated
            .iter()
            .filter(|(_, day)| *day >= history_start && *day <= last_day)
            .copied()
            .collect();
        let ids: Vec<String> = scanned.iter().map(|(a, _)| a.id.clone()).collect();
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
        // The income the debt ratio counts: only the light report needs it.
        let income_exclusions = if full {
            IncomeExclusions::default()
        } else {
            let income_categories = self
                .taxonomy_service
                .get_taxonomy(INCOME_TAXONOMY)?
                .map(|t| t.categories)
                .unwrap_or_default();
            IncomeExclusions::new(
                &treasury_settings.debt_ratio_excluded_income,
                &category_meta(&income_categories),
            )
        };

        let fx = self.fx_service.as_ref();
        // One rate per report, the spending report's convention, for flows and balances alike.
        let fx_as_of = end.date_naive();
        let mut quality = CalculationQuality::default();
        let mut month_sums = vec![FlowSums::default(); windows.len()];
        let mut counted_income = vec![Decimal::ZERO; if full { 0 } else { windows.len() }];
        // The Spending figure of every month since `history_start`, for the reserve.
        let mut monthly_spending: BTreeMap<NaiveDate, Decimal> = BTreeMap::new();
        for (activity, day) in &scanned {
            let Some(account_type) = account_types.get(&activity.account_id) else {
                continue;
            };
            let in_window = activity.activity_date >= start && activity.activity_date <= end;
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
            let Some(converted) = native.convert(fx, &activity.currency, base_currency, fx_as_of)
            else {
                if in_window {
                    quality.record_missing(&activity.currency);
                }
                continue;
            };
            *monthly_spending.entry(month_start(*day)).or_default() += converted.spending;
            if in_window {
                if let Some(index) = month_index(first_day, *day).filter(|i| *i < windows.len()) {
                    month_sums[index].add(&converted);
                    if !full {
                        let counted = native.income
                            - income_exclusions.excluded_native(
                                &activity.id,
                                native.income,
                                &assignments,
                                &splits,
                            );
                        if !counted.is_zero() {
                            // The activity's rate exists: its flows were just converted.
                            counted_income[index] += crate::fx::convert(
                                fx,
                                counted,
                                &activity.currency,
                                base_currency,
                                fx_as_of,
                            )
                            .unwrap_or_default();
                        }
                    }
                }
            }
        }

        let mut books: Vec<(&str, BalanceBook)> = Vec::with_capacity(retained.len());
        for account_id in &retained {
            let days: Vec<(NaiveDate, Decimal)> = self
                .valuation_repo
                .get_daily_cash_balances(account_id, None, Some(last_day.max(today)))
                .map_err(|e| anyhow::anyhow!(e.to_string()))?
                .into_iter()
                .filter(|cash| cash.value_status != ValuationStatus::Unavailable)
                .map(|cash| (cash.valuation_date, cash.cash_balance))
                .collect();
            let currency = account_by_id
                .get(account_id.as_str())
                .map(|a| a.currency.as_str())
                .unwrap_or(base_currency);
            match crate::fx::convert(fx, Decimal::ONE, currency, base_currency, fx_as_of) {
                Some(rate) => books.push((account_id.as_str(), BalanceBook { days, rate })),
                None if days.iter().any(|(_, cash)| !cash.is_zero()) => {
                    quality.record_missing(currency)
                }
                None => {}
            }
        }
        let balance_on = |day: NaiveDate| -> Decimal { books.iter().map(|(_, b)| b.on(day)).sum() };

        let mut totals = FlowSums::default();
        for ((from, to), sums) in windows.iter().zip(month_sums) {
            let opening = balance_on(*from - Duration::days(1));
            let closing = balance_on(*to);
            totals.add(&sums);
            report.months.push(TreasuryMonth {
                month: month_key(*from),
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

        let days: Vec<NaiveDate> = if full {
            first_day
                .iter_days()
                .take_while(|day| *day <= last_day.min(today))
                .collect()
        } else {
            vec![]
        };
        report.daily_balances = days
            .iter()
            .map(|day| TreasuryDailyBalance {
                date: day.to_string(),
                balance: decimal_to_f64(balance_on(*day)),
            })
            .collect();
        let closing_day = last_day.min(today);
        report.accounts = retained
            .iter()
            .filter_map(|id| account_by_id.get(id.as_str()))
            .map(|account| {
                let book = books
                    .iter()
                    .find(|(id, _)| *id == account.id)
                    .map(|(_, b)| b);
                let on = |day: NaiveDate| book.map(|b| b.on(day)).unwrap_or_default();
                TreasuryAccount {
                    id: account.id.clone(),
                    name: account.name.clone(),
                    account_type: account.account_type.clone(),
                    group: account.group.clone(),
                    currency: account.currency.clone(),
                    level: level_of(account).unwrap_or(LiquidityLevel::Immediate),
                    level_is_set: treasury_settings.liquidity_levels.contains_key(&account.id),
                    balances: days.iter().map(|day| decimal_to_f64(on(*day))).collect(),
                    closing_balance: decimal_to_f64(on(closing_day)),
                }
            })
            .collect();

        // The reserve: cash over the Spending tab's average monthly spending.
        let reserve_at = |day: NaiveDate| -> (Decimal, Option<ReserveAverage>) {
            (
                balance_on(day),
                reserve_average(&monthly_spending, data_start, day),
            )
        };
        report.reserve = {
            let (cash, average) = reserve_at(closing_day);
            let mut reserve = reserve_figures(cash, average.as_ref());
            reserve.history = windows
                .iter()
                .filter(|(from, _)| full && *from <= today)
                .map(|(from, to)| {
                    let day = (*to).min(today);
                    let (cash, average) = reserve_at(day);
                    let figures = reserve_figures(cash, average.as_ref());
                    TreasuryReservePoint {
                        month: month_key(*from),
                        date: day.to_string(),
                        cash: figures.cash,
                        average_monthly_spending: figures.average_monthly_spending,
                        months_covered: figures.months_covered,
                    }
                })
                .collect();
            reserve
        };
        if !full {
            report.account_ids = retained;
            report.calculation_quality = quality;
            return Ok(Built {
                report,
                counted_income,
                excluded_income: treasury_settings.debt_ratio_excluded_income,
            });
        }

        // Transfers between the user's own accounts, at least one leg retained.
        let groups: Vec<String> = dated
            .iter()
            .filter(|(a, day)| {
                *day >= first_day
                    && *day <= last_day
                    && matches!(a.effective_type(), "TRANSFER_IN" | "TRANSFER_OUT")
            })
            .filter_map(|(a, _)| a.source_group_id.clone())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        let legs = self
            .activity_repo
            .get_activities_by_source_group_ids(&groups)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        let pairs = TransferPairResolution::from_activities(&legs);
        let mut transfer_sums: BTreeMap<(String, String, String), (Decimal, u32)> = BTreeMap::new();
        let mut reached: HashSet<String> = HashSet::new();
        for pair in pairs.pairs() {
            let (out, into) = (&pair.transfer_out, &pair.transfer_in);
            // The retained leg dates the transfer; the outgoing one when both are.
            let dating = if retained_set.contains(out.account_id.as_str()) {
                out
            } else if retained_set.contains(into.account_id.as_str()) {
                into
            } else {
                continue;
            };
            let day = activity_date_in_user_timezone(dating.activity_date, timezone);
            if day < first_day || day > last_day || !dating.is_posted() {
                continue;
            }
            let Some(amount) = crate::fx::convert(
                fx,
                activity_abs_amount(dating),
                &dating.currency,
                base_currency,
                fx_as_of,
            ) else {
                quality.record_missing(&dating.currency);
                continue;
            };
            let entry = transfer_sums
                .entry((
                    month_key(day),
                    out.account_id.clone(),
                    into.account_id.clone(),
                ))
                .or_default();
            entry.0 += amount;
            entry.1 += 1;
            reached.insert(out.account_id.clone());
            reached.insert(into.account_id.clone());
        }
        report.transfers = transfer_sums
            .into_iter()
            .map(|((month, from, to), (amount, count))| TreasuryTransfer {
                month,
                from_account_id: from,
                to_account_id: to,
                amount: decimal_to_f64(amount),
                count,
            })
            .collect();
        if !reached.is_empty() {
            let mut counterparts = self
                .account_repo
                .list(None, None, Some(&reached.into_iter().collect::<Vec<_>>()))
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;
            counterparts.sort_by(|a, b| a.name.cmp(&b.name));
            report.transfer_accounts = counterparts
                .iter()
                .map(|account| TreasuryCounterpart {
                    id: account.id.clone(),
                    name: account.name.clone(),
                    account_type: account.account_type.clone(),
                    level: level_of(account),
                    retained: retained_set.contains(account.id.as_str()),
                })
                .collect();
        }

        // Interest, fees and taxes, per calendar year the period touches.
        let mut charges: BTreeMap<(i32, String), ChargeSums> = BTreeMap::new();
        for (activity, day) in &dated {
            if day.year() < first_day.year()
                || day.year() > last_day.year()
                || *day > today
                || !activity.is_posted()
            {
                continue;
            }
            let Some(account_type) = account_types.get(&activity.account_id) else {
                continue;
            };
            let native = ChargeSums::of_activity(
                activity,
                account_type,
                net_amount(activity, &account_types),
            );
            if native.is_zero() {
                continue;
            }
            match native.convert(fx, &activity.currency, base_currency, fx_as_of) {
                Some(converted) => charges
                    .entry((day.year(), activity.account_id.clone()))
                    .or_default()
                    .add(&converted),
                // The note speaks of the period, as for the flows.
                None if *day >= first_day && *day <= last_day => {
                    quality.record_missing(&activity.currency)
                }
                None => {}
            }
        }
        for year in first_day.year()..=last_day.year() {
            for account_id in &retained {
                let Some(sums) = charges.get(&(year, account_id.clone())) else {
                    continue;
                };
                let year_end = NaiveDate::from_ymd_opt(year, 12, 31).unwrap_or(last_day);
                let average = books
                    .iter()
                    .find(|(id, _)| id == account_id)
                    .and_then(|(_, book)| book.average(year_start(year), year_end.min(today)))
                    .unwrap_or_default();
                report.charges.push(TreasuryYearCharges {
                    year,
                    account_id: account_id.clone(),
                    interest: decimal_to_f64(sums.interest),
                    effective_rate: (average > Decimal::ZERO)
                        .then(|| decimal_to_f64(sums.interest / average)),
                    fees: decimal_to_f64(sums.fees),
                    taxes: decimal_to_f64(sums.taxes),
                    partial: year_end > today,
                });
            }
        }

        // The forecast starts today whatever the period, so at today's rates, not at the
        // period's end: each account's posted cash movements of the last two years.
        let today_books: Vec<(&str, &BalanceBook, Decimal)> = books
            .iter()
            .filter_map(|(account_id, book)| {
                let currency = account_by_id
                    .get(account_id)
                    .map(|a| a.currency.as_str())
                    .unwrap_or(base_currency);
                let rate = crate::fx::convert(fx, Decimal::ONE, currency, base_currency, today)?;
                Some((*account_id, book, rate))
            })
            .collect();
        let since = recurrence_history_start(today);
        let window: Vec<&(&Activity, NaiveDate)> = dated
            .iter()
            .filter(|(_, day)| *day >= since && *day <= today)
            .collect();
        // The recurring payments screen decides by payee: each movement carries its own.
        let window_ids: Vec<String> = window.iter().map(|(a, _)| a.id.clone()).collect();
        let payees = ActivityPayees::load(self.payee_repo.as_ref(), &window_ids).await?;
        let decisions = PayeeDecisions::of(&self.subscription_repo.list().await?);
        let movements: Vec<Movement> = window
            .into_iter()
            .filter_map(|(activity, day)| {
                let (_, _, rate) = today_books
                    .iter()
                    .find(|(id, _, _)| *id == activity.account_id)?;
                let amount = net_amount(activity, &account_types) * *rate;
                Some(Movement {
                    payee_id: payees.payee(&activity.id).map(|payee| payee.id.clone()),
                    ..cash_movement(activity, *day, decimal_to_f64(amount))
                })
            })
            .collect();
        let starting: Vec<StartingBalance> = today_books
            .iter()
            .map(|(account_id, book, rate)| {
                // As in `accounts`: an account no level fits counts as available now.
                let level = account_by_id
                    .get(account_id)
                    .and_then(|account| level_of(account))
                    .unwrap_or(LiquidityLevel::Immediate);
                StartingBalance {
                    account_id: account_id.to_string(),
                    balance: decimal_to_f64(book.native_on(today) * *rate),
                    is_card: level == LiquidityLevel::Card,
                    is_everyday: matches!(level, LiquidityLevel::Immediate | LiquidityLevel::Card),
                }
            })
            .collect();
        report.forecast = recurring::project(
            &movements,
            &starting,
            &treasury_settings.dismissed_recurrences,
            &decisions,
            today,
        );

        report.account_ids = retained;
        report.calculation_quality = quality;
        Ok(Built::empty(report))
    }
}

/// How much of the report to build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Detail {
    Full,
    /// The months' flows, the accounts and today's reserve: what the debt ratio and the
    /// financial profile read.
    MonthsAndReserve,
}

struct Built {
    report: TreasuryReport,
    /// Per month of the report, the income the debt ratio counts (`MonthsAndReserve` only).
    counted_income: Vec<Decimal>,
    excluded_income: std::collections::BTreeSet<String>,
}

impl Built {
    fn empty(report: TreasuryReport) -> Self {
        let months = report.months.len();
        Self {
            report,
            counted_income: vec![Decimal::ZERO; months],
            excluded_income: Default::default(),
        }
    }
}

/// The first day the recurring operations are looked for from, on `today`.
pub(crate) fn recurrence_history_start(today: NaiveDate) -> NaiveDate {
    add_months(month_start(today), -RECURRENCE_HISTORY_MONTHS)
}

/// One activity's cash movement as the recurring operations are found in: `amount` is its
/// signed effect on the account, in the forecast's currency. Its label is the bank's
/// wording: the description, else the note; only interest recurs without one (see
/// `recurring`).
pub(crate) fn cash_movement(activity: &Activity, day: NaiveDate, amount: f64) -> Movement {
    Movement {
        account_id: activity.account_id.clone(),
        day,
        amount,
        label: bank_label(activity)
            .map(str::trim)
            .unwrap_or_default()
            .to_string(),
        own_transfer: is_linked_transfer(activity),
        interest: activity.effective_type() == "INTEREST",
        payee_id: None,
    }
}

/// Interest received, fees and taxes paid, while they are summed.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct ChargeSums {
    interest: Decimal,
    fees: Decimal,
    taxes: Decimal,
}

impl ChargeSums {
    /// One posted activity's interest, fees and taxes, in its own currency. `cash` is its
    /// signed effect on the account's cash. A standalone fee or tax is its cash; another
    /// activity's fee and tax fields are included in its amount, and only told apart here.
    fn of_activity(activity: &Activity, account_type: &str, cash: Decimal) -> Self {
        let fee_field = activity.fee.unwrap_or_default().abs();
        let tax_field = activity.tax.unwrap_or_default().abs();
        match activity.effective_type() {
            // A card's interest is charged, not earned.
            "INTEREST" if account_type == account_types::CREDIT_CARD => Self {
                fees: -cash,
                taxes: tax_field,
                ..Self::default()
            },
            "INTEREST" => Self {
                interest: cash,
                taxes: tax_field,
                fees: fee_field,
            },
            "FEE" => Self {
                fees: -cash,
                taxes: tax_field,
                ..Self::default()
            },
            "TAX" => Self {
                taxes: -cash,
                fees: fee_field,
                ..Self::default()
            },
            _ => Self {
                fees: fee_field,
                taxes: tax_field,
                ..Self::default()
            },
        }
    }

    fn is_zero(&self) -> bool {
        *self == Self::default()
    }

    fn convert(
        &self,
        fx: &dyn FxServiceTrait,
        from: &str,
        to: &str,
        as_of: NaiveDate,
    ) -> Option<Self> {
        let convert = |amount: Decimal| {
            if amount.is_zero() {
                Some(amount)
            } else {
                crate::fx::convert(fx, amount, from, to, as_of)
            }
        };
        Some(Self {
            interest: convert(self.interest)?,
            fees: convert(self.fees)?,
            taxes: convert(self.taxes)?,
        })
    }

    fn add(&mut self, other: &Self) {
        self.interest += other.interest;
        self.fees += other.fees;
        self.taxes += other.taxes;
    }
}

/// The Spending tab's average monthly spending over the complete months before a day.
#[derive(Debug, Clone, PartialEq)]
struct ReserveAverage {
    monthly: Decimal,
    from: NaiveDate,
    to: NaiveDate,
}

/// The average over the (at most) twelve complete months that end on or before `day` —
/// its own month when `day` is that month's last day — and start no earlier than the
/// accounts' history. `None` before a first complete month.
fn reserve_average(
    monthly_spending: &BTreeMap<NaiveDate, Decimal>,
    data_start: Option<NaiveDate>,
    day: NaiveDate,
) -> Option<ReserveAverage> {
    // The first complete month: a history starting on the 20th has only a third of its
    // first month, which would read as a frugal month.
    let data_start = data_start?;
    let data_start = if data_start.day() == 1 {
        data_start
    } else {
        add_months(month_start(data_start), 1)
    };
    let next_day = day + Duration::days(1);
    let last = if next_day.month() != day.month() {
        month_start(day)
    } else {
        add_months(month_start(day), -1)
    };
    let first = add_months(last, -(RESERVE_MONTHS as i32 - 1)).max(data_start);
    if last < first {
        return None;
    }
    let months = month_index(first, last)? as u32 + 1;
    let total: Decimal = monthly_spending.range(first..=last).map(|(_, v)| *v).sum();
    Some(ReserveAverage {
        monthly: total / Decimal::from(months),
        from: first,
        to: last,
    })
}

fn reserve_figures(cash: Decimal, average: Option<&ReserveAverage>) -> TreasuryReserve {
    let monthly = average.map(|a| a.monthly).unwrap_or_default();
    TreasuryReserve {
        months_covered: (monthly > Decimal::ZERO).then(|| decimal_to_f64(cash / monthly)),
        cash: decimal_to_f64(cash),
        average_monthly_spending: decimal_to_f64(monthly),
        average_from: average.map(|a| month_key(a.from)),
        average_to: average.map(|a| month_key(a.to)),
        history: vec![],
    }
}

fn month_key(day: NaiveDate) -> String {
    format!("{:04}-{:02}", day.year(), day.month())
}

fn month_start(day: NaiveDate) -> NaiveDate {
    day.with_day(1).unwrap_or(day)
}

fn year_start(year: i32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, 1, 1).unwrap_or(NaiveDate::MIN)
}

/// The first of the month `months` away from `first_of_month`'s.
fn add_months(first_of_month: NaiveDate, months: i32) -> NaiveDate {
    let index = first_of_month.year() * 12 + first_of_month.month0() as i32 + months;
    NaiveDate::from_ymd_opt(index.div_euclid(12), index.rem_euclid(12) as u32 + 1, 1)
        .unwrap_or(first_of_month)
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
        self.native_on(day) * self.rate
    }

    /// [`Self::on`], in the account's own currency.
    fn native_on(&self, day: NaiveDate) -> Decimal {
        let after = self.days.partition_point(|(date, _)| *date <= day);
        after
            .checked_sub(1)
            .map(|i| self.days[i].1)
            .unwrap_or(Decimal::ZERO)
    }

    /// The mean day-end cash over `from..=to`, from the account's first valuation on;
    /// `None` when no day of the range has one.
    fn average(&self, from: NaiveDate, to: NaiveDate) -> Option<Decimal> {
        let first = self.days.first()?.0.max(from);
        if first > to {
            return None;
        }
        let days: Vec<Decimal> = first
            .iter_days()
            .take_while(|day| *day <= to)
            .map(|day| self.on(day))
            .collect();
        Some(days.iter().sum::<Decimal>() / Decimal::from(days.len()))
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

    #[test]
    fn months_step_across_years() {
        assert_eq!(add_months(date(2026, 1, 1), -1), date(2025, 12, 1));
        assert_eq!(add_months(date(2026, 1, 1), -12), date(2025, 1, 1));
        assert_eq!(add_months(date(2025, 11, 1), 3), date(2026, 2, 1));
    }

    #[test]
    fn the_reserve_averages_the_complete_months_before_the_day() {
        let spending: BTreeMap<NaiveDate, Decimal> = (1..=12)
            .map(|m| (date(2025, m, 1), dec(100 * m as i64)))
            .chain([(date(2026, 1, 1), dec(5000))])
            .collect();
        // Mid-January: January is not over; the history starts on 10 February, so March,
        // its first complete month, to December 2025.
        let mid_january =
            reserve_average(&spending, Some(date(2025, 2, 10)), date(2026, 1, 15)).unwrap();
        assert_eq!(
            (mid_january.from, mid_january.to),
            (date(2025, 3, 1), date(2025, 12, 1))
        );
        assert_eq!(
            mid_january.monthly,
            dec((3..=12).map(|m| 100 * m).sum::<i64>()) / dec(10)
        );
        // A history starting on the 1st has its first month whole.
        let from_the_first =
            reserve_average(&spending, Some(date(2025, 2, 1)), date(2026, 1, 15)).unwrap();
        assert_eq!(from_the_first.from, date(2025, 2, 1));
        // On the 31st, January counts, and the window slides to twelve months.
        let end_of_january =
            reserve_average(&spending, Some(date(2024, 6, 1)), date(2026, 1, 31)).unwrap();
        assert_eq!(
            (end_of_january.from, end_of_january.to),
            (date(2025, 2, 1), date(2026, 1, 1))
        );
        // No complete month yet.
        assert_eq!(
            reserve_average(&spending, Some(date(2026, 1, 3)), date(2026, 1, 20)),
            None
        );
        assert_eq!(reserve_average(&spending, None, date(2026, 1, 20)), None);
    }

    #[test]
    fn the_reserve_is_the_cash_over_the_average_spending() {
        let average = ReserveAverage {
            monthly: dec(500),
            from: date(2025, 1, 1),
            to: date(2025, 12, 1),
        };
        let reserve = reserve_figures(dec(3700), Some(&average));
        assert_eq!(reserve.months_covered, Some(7.4));
        assert_eq!(reserve.average_from.as_deref(), Some("2025-01"));
        assert_eq!(reserve.average_to.as_deref(), Some("2025-12"));
        assert_eq!(reserve_figures(dec(3700), None).months_covered, None);
    }

    #[test]
    fn the_average_balance_starts_with_the_account_history() {
        let book = BalanceBook {
            days: vec![(date(2026, 1, 11), dec(100)), (date(2026, 1, 21), dec(200))],
            rate: Decimal::ONE,
        };
        // 10 days at 100 and 11 at 200, from the 11th to the 31st.
        assert_eq!(
            book.average(date(2026, 1, 1), date(2026, 1, 31)),
            Some(dec(3200) / dec(21))
        );
        assert_eq!(book.average(date(2025, 1, 1), date(2025, 12, 31)), None);
    }

    fn activity(kind: &str, fee: Option<i64>, tax: Option<i64>) -> Activity {
        Activity {
            id: "a".to_string(),
            account_id: "account".to_string(),
            asset_id: None,
            activity_type: kind.to_string(),
            activity_type_override: None,
            source_type: None,
            subtype: None,
            status: wealthfolio_core::activities::ActivityStatus::Posted,
            activity_date: Utc::now(),
            settlement_date: None,
            quantity: None,
            unit_price: None,
            amount: None,
            fee: fee.map(dec),
            tax: tax.map(dec),
            currency: "EUR".to_string(),
            fx_rate: None,
            notes: None,
            description: None,
            metadata: None,
            source_system: None,
            source_record_id: None,
            source_group_id: None,
            idempotency_key: None,
            import_run_id: None,
            is_user_modified: false,
            needs_review: false,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn a_movement_is_labelled_by_its_bank_text_never_by_its_type() {
        let day = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let unlabelled = cash_movement(&activity("INTEREST", None, None), day, 12.0);
        assert_eq!(unlabelled.label, "");
        assert!(unlabelled.interest);
        let deposit = cash_movement(&activity("DEPOSIT", None, None), day, 500.0);
        assert_eq!((deposit.label.as_str(), deposit.interest), ("", false));
        let labelled = Activity {
            notes: Some("  INTERETS 2026 ".to_string()),
            ..activity("DEPOSIT", None, None)
        };
        let movement = cash_movement(&labelled, day, 12.0);
        assert_eq!(movement.label, "INTERETS 2026");
        assert!(!movement.interest);
        // The bank's description wins over a note the user wrote.
        let described = Activity {
            description: Some(" VIR LIVRET A ".to_string()),
            notes: Some("savings".to_string()),
            ..activity("DEPOSIT", None, None)
        };
        assert_eq!(cash_movement(&described, day, 12.0).label, "VIR LIVRET A");
    }

    #[test]
    fn interest_fees_and_taxes_come_from_their_activities_and_fields() {
        let interest =
            ChargeSums::of_activity(&activity("INTEREST", None, Some(3)), "CASH", dec(12));
        assert_eq!(
            (interest.interest, interest.fees, interest.taxes),
            (dec(12), dec(0), dec(3))
        );
        let card_interest =
            ChargeSums::of_activity(&activity("INTEREST", None, None), "CREDIT_CARD", dec(-9));
        assert_eq!(
            (card_interest.interest, card_interest.fees),
            (dec(0), dec(9))
        );
        let fee = ChargeSums::of_activity(&activity("FEE", None, None), "CASH", dec(-4));
        assert_eq!(fee.fees, dec(4));
        let tax = ChargeSums::of_activity(&activity("TAX", None, None), "CASH", dec(-30));
        assert_eq!(tax.taxes, dec(30));
        let withdrawal =
            ChargeSums::of_activity(&activity("WITHDRAWAL", Some(2), None), "CASH", dec(-100));
        assert_eq!((withdrawal.fees, withdrawal.taxes), (dec(2), dec(0)));
        assert!(
            ChargeSums::of_activity(&activity("DEPOSIT", None, None), "CASH", dec(50)).is_zero()
        );
    }
}
