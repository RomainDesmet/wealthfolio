use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration as StdDuration, Instant};

use anyhow::{anyhow, Result};
use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, TimeZone, Utc};
use rust_decimal::prelude::ToPrimitive;
use wealthfolio_core::accounts::{
    account_supports_purpose, AccountPurpose, AccountRepositoryTrait,
};
use wealthfolio_core::activities::ActivityRepositoryTrait;
use wealthfolio_core::goals::goal_insights::compute_savings_goals_insights;
use wealthfolio_core::goals::{GoalServiceTrait, GoalStatusReason};
use wealthfolio_core::limits::ContributionLimitServiceTrait;
use wealthfolio_core::planning::GoalProgressStatus;
use wealthfolio_core::portfolio::allocation::AllocationServiceTrait;
use wealthfolio_core::portfolio::snapshot::SnapshotRepositoryTrait;
use wealthfolio_core::portfolios::{AccountScope, PortfolioServiceTrait};
use wealthfolio_core::taxonomies::TaxonomyServiceTrait;
use wealthfolio_core::utils::time_utils::{
    activity_date_in_user_timezone, parse_user_timezone_or_default, user_today,
};

use super::checks::{self, AccountUpdates, Debit, EnvelopeUse, GoalState, Line};
use super::model::{
    Alert, AlertCounts, AlertDismissal, AlertDismissals, AlertKind, AlertSettings, AlertsReport,
};
use crate::activity_classification::SpendingClassification;
use crate::activity_classification::{activity_abs_amount, classify_activity, decimal_to_f64};
use crate::analytics::model::ReportRequest;
use crate::analytics::service::AnalyticsService;
use crate::settings::{SpendingSettingsRepositoryTrait, SpendingSettingsService};
use crate::treasury::{TreasuryRequest, TreasuryService};

const SPENDING_TAXONOMY: &str = "spending_categories";
const SETTING_KEY_SETTINGS: &str = "alerts.settings";
const SETTING_KEY_DISMISSED: &str = "alerts.dismissed";
/// Computed alerts are reused this long: the Santé page and the badge ask often, the
/// figures behind them move slowly.
const CACHE_TTL: StdDuration = StdDuration::from_secs(5 * 60);
/// The history the debits and the updates are read from, in days.
const HISTORY_DAYS: i64 = 800;
/// The snapshot source of balances the engine computes itself, which are not updates.
const CALCULATED_SNAPSHOT_SOURCE: &str = "CALCULATED";

/// What the alerts are computed from: the services of the screens that show each figure.
pub struct AlertSources {
    pub treasury: Arc<TreasuryService>,
    pub analytics: Arc<AnalyticsService>,
    pub spending_settings: Arc<SpendingSettingsService>,
    /// The app settings table: alert settings and dismissals are kept there.
    pub settings_repo: Arc<dyn SpendingSettingsRepositoryTrait>,
    pub taxonomy_service: Arc<dyn TaxonomyServiceTrait>,
    pub activity_repo: Arc<dyn ActivityRepositoryTrait>,
    pub account_repo: Arc<dyn AccountRepositoryTrait>,
    pub snapshot_repo: Arc<dyn SnapshotRepositoryTrait>,
    pub goal_service: Arc<dyn GoalServiceTrait>,
    pub limits_service: Arc<dyn ContributionLimitServiceTrait>,
    pub portfolio_service: Arc<dyn PortfolioServiceTrait>,
    pub allocation_service: Arc<dyn AllocationServiceTrait>,
}

/// The alert settings and dismissals, in the app settings table.
pub struct AlertStore {
    repo: Arc<dyn SpendingSettingsRepositoryTrait>,
}

impl AlertStore {
    pub fn new(repo: Arc<dyn SpendingSettingsRepositoryTrait>) -> Self {
        Self { repo }
    }

    /// The settings; unreadable values fall back to their defaults.
    pub async fn settings(&self) -> Result<AlertSettings> {
        let Some(json) = self.repo.get_setting(SETTING_KEY_SETTINGS).await? else {
            return Ok(AlertSettings::default());
        };
        Ok(match serde_json::from_str::<AlertSettings>(&json) {
            Ok(settings) => settings.sanitized(),
            Err(error) => {
                log::warn!("Ignoring unreadable {SETTING_KEY_SETTINGS}: {error}");
                AlertSettings::default()
            }
        })
    }

    pub async fn save_settings(&self, settings: &AlertSettings) -> Result<()> {
        self.repo
            .set_setting(SETTING_KEY_SETTINGS, &serde_json::to_string(settings)?)
            .await
    }

    pub async fn dismissals(&self) -> Result<AlertDismissals> {
        let Some(json) = self.repo.get_setting(SETTING_KEY_DISMISSED).await? else {
            return Ok(AlertDismissals::new());
        };
        Ok(serde_json::from_str(&json).unwrap_or_else(|error| {
            log::warn!("Ignoring unreadable {SETTING_KEY_DISMISSED}: {error}");
            AlertDismissals::new()
        }))
    }

    pub async fn save_dismissals(&self, dismissals: &AlertDismissals) -> Result<()> {
        self.repo
            .set_setting(SETTING_KEY_DISMISSED, &serde_json::to_string(dismissals)?)
            .await
    }
}

struct CachedAlerts {
    at: Instant,
    computed_at: DateTime<Utc>,
    timezone: String,
    base_currency: String,
    alerts: Vec<Alert>,
    unavailable: Vec<AlertKind>,
}

/// Finary-like alerts for the Health Center: figures the other screens compute, read on
/// demand when the Santé page or its badge asks, kept a few minutes. Nothing runs in the
/// background and nothing is sent anywhere.
pub struct AlertsService {
    sources: AlertSources,
    store: AlertStore,
    cache: tokio::sync::Mutex<Option<CachedAlerts>>,
    /// One dismissal or settings change at a time: each reads, merges and writes.
    write_lock: tokio::sync::Mutex<()>,
}

impl AlertsService {
    pub fn new(sources: AlertSources) -> Self {
        let store = AlertStore::new(sources.settings_repo.clone());
        Self {
            sources,
            store,
            cache: tokio::sync::Mutex::new(None),
            write_lock: tokio::sync::Mutex::new(()),
        }
    }

    pub async fn settings(&self) -> Result<AlertSettings> {
        self.store.settings().await
    }

    /// Replaces the settings (brought into their ranges) and forgets the computed alerts.
    pub async fn update_settings(&self, settings: AlertSettings) -> Result<AlertSettings> {
        let _one_at_a_time = self.write_lock.lock().await;
        let settings = settings.sanitized();
        self.store.save_settings(&settings).await?;
        *self.cache.lock().await = None;
        Ok(settings)
    }

    /// The alerts of the moment; `refresh` computes them again instead of reusing the
    /// ones computed in the last minutes.
    pub async fn report(
        &self,
        timezone: &str,
        base_currency: &str,
        refresh: bool,
    ) -> Result<AlertsReport> {
        let (computed_at, alerts, unavailable) =
            self.computed(timezone, base_currency, refresh).await?;
        let dismissals = self.store.dismissals().await?;
        Ok(assemble(
            computed_at,
            base_currency,
            alerts,
            unavailable,
            &dismissals,
        ))
    }

    /// Hides the alert until its figure moves materially.
    pub async fn dismiss(
        &self,
        alert_id: &str,
        timezone: &str,
        base_currency: &str,
    ) -> Result<AlertsReport> {
        let _one_at_a_time = self.write_lock.lock().await;
        let (computed_at, alerts, unavailable) =
            self.computed(timezone, base_currency, false).await?;
        let alert = alerts
            .iter()
            .find(|alert| alert.id == alert_id)
            .ok_or_else(|| anyhow!("No current alert has this id"))?;
        let mut dismissals = self.store.dismissals().await?;
        dismissals.insert(
            alert.id.clone(),
            AlertDismissal {
                watch_value: alert.watch_value,
                dismissed_at: Utc::now(),
            },
        );
        // Dismissals of alerts gone for good are dropped: an alert that comes back later
        // is a new one. A check that could not run keeps its dismissals.
        dismissals.retain(|id, _| {
            alerts.iter().any(|alert| &alert.id == id)
                || unavailable.iter().any(|kind| id.starts_with(kind.as_str()))
        });
        self.store.save_dismissals(&dismissals).await?;
        Ok(assemble(
            computed_at,
            base_currency,
            alerts,
            unavailable,
            &dismissals,
        ))
    }

    /// Shows a dismissed alert again.
    pub async fn restore(
        &self,
        alert_id: &str,
        timezone: &str,
        base_currency: &str,
    ) -> Result<AlertsReport> {
        let _one_at_a_time = self.write_lock.lock().await;
        let mut dismissals = self.store.dismissals().await?;
        if dismissals.remove(alert_id).is_some() {
            self.store.save_dismissals(&dismissals).await?;
        }
        let (computed_at, alerts, unavailable) =
            self.computed(timezone, base_currency, false).await?;
        Ok(assemble(
            computed_at,
            base_currency,
            alerts,
            unavailable,
            &dismissals,
        ))
    }

    /// The cached alerts when fresh, else new ones. The cache lock is held while computing,
    /// so the page and the badge asking together compute once.
    async fn computed(
        &self,
        timezone: &str,
        base_currency: &str,
        refresh: bool,
    ) -> Result<(DateTime<Utc>, Vec<Alert>, Vec<AlertKind>)> {
        let mut cache = self.cache.lock().await;
        if let Some(cached) = cache.as_ref() {
            if !refresh
                && cached.at.elapsed() < CACHE_TTL
                && cached.timezone == timezone
                && cached.base_currency == base_currency
            {
                return Ok((
                    cached.computed_at,
                    cached.alerts.clone(),
                    cached.unavailable.clone(),
                ));
            }
        }
        let settings = self.store.settings().await?;
        let (alerts, unavailable) = self.compute(&settings, timezone, base_currency).await;
        let computed_at = Utc::now();
        *cache = Some(CachedAlerts {
            at: Instant::now(),
            computed_at,
            timezone: timezone.to_string(),
            base_currency: base_currency.to_string(),
            alerts: alerts.clone(),
            unavailable: unavailable.clone(),
        });
        Ok((computed_at, alerts, unavailable))
    }

    /// Every enabled check; one whose data fails to load is reported unavailable, the
    /// others still run.
    async fn compute(
        &self,
        settings: &AlertSettings,
        timezone: &str,
        base_currency: &str,
    ) -> (Vec<Alert>, Vec<AlertKind>) {
        let today = user_today(parse_user_timezone_or_default(timezone));
        let (low_balance, unusual, large_debit, goals, envelopes, concentration, stale) = futures::join!(
            self.when(
                settings,
                AlertKind::LowBalance,
                self.low_balance(settings, timezone, base_currency)
            ),
            self.when(
                settings,
                AlertKind::UnusualSpending,
                self.unusual_spending(settings, timezone, base_currency, today)
            ),
            self.when(
                settings,
                AlertKind::LargeDebit,
                self.large_debits(settings, timezone, today)
            ),
            self.when(settings, AlertKind::GoalCompromised, self.goals(today)),
            self.when(
                settings,
                AlertKind::EnvelopeNearlyFull,
                self.envelopes(settings, base_currency, today)
            ),
            self.when(
                settings,
                AlertKind::Concentration,
                self.concentration(settings, base_currency)
            ),
            self.when(
                settings,
                AlertKind::StaleAccount,
                self.stale_accounts(settings, timezone, today)
            ),
        );
        let mut alerts = Vec::new();
        let mut unavailable = Vec::new();
        for (kind, result) in [
            (AlertKind::LowBalance, low_balance),
            (AlertKind::UnusualSpending, unusual),
            (AlertKind::LargeDebit, large_debit),
            (AlertKind::GoalCompromised, goals),
            (AlertKind::EnvelopeNearlyFull, envelopes),
            (AlertKind::Concentration, concentration),
            (AlertKind::StaleAccount, stale),
        ] {
            match result {
                Ok(found) => alerts.extend(found),
                Err(error) => {
                    log::warn!("Alert check {} unavailable: {error}", kind.as_str());
                    unavailable.push(kind);
                }
            }
        }
        checks::sort_alerts(&mut alerts);
        (alerts, unavailable)
    }

    /// Runs `check` only when its alerts are enabled.
    async fn when(
        &self,
        settings: &AlertSettings,
        kind: AlertKind,
        check: impl std::future::Future<Output = Result<Vec<Alert>>>,
    ) -> Result<Vec<Alert>> {
        if settings.is_enabled(kind) {
            check.await
        } else {
            Ok(vec![])
        }
    }

    /// The Treasury tab's forecast, its band included.
    async fn low_balance(
        &self,
        settings: &AlertSettings,
        timezone: &str,
        base_currency: &str,
    ) -> Result<Vec<Alert>> {
        let today = user_today(parse_user_timezone_or_default(timezone));
        let (start_date, end_date) = local_bounds(timezone, today, today);
        let report = self
            .sources
            .treasury
            .report(
                TreasuryRequest {
                    start_date,
                    end_date,
                    account_ids: None,
                },
                timezone,
                base_currency,
            )
            .await?;
        let threshold = match settings.low_balance.threshold {
            Some(threshold) => threshold,
            None => self
                .sources
                .treasury
                .settings()
                .await?
                .low_balance_threshold
                .unwrap_or(0.0),
        };
        Ok(checks::low_balance_alerts(
            &report,
            threshold.max(0.0),
            settings.low_balance.horizon_days,
        ))
    }

    /// The Spending report over the last complete month and the twelve before, by top
    /// category.
    async fn unusual_spending(
        &self,
        settings: &AlertSettings,
        timezone: &str,
        base_currency: &str,
        today: NaiveDate,
    ) -> Result<Vec<Alert>> {
        let spending = self.sources.spending_settings.get().await?;
        if !spending.enabled || spending.account_ids.is_empty() {
            return Ok(vec![]);
        }
        let first = first_of_month(today, -13);
        let last = first_of_month(today, 0) - Duration::days(1);
        let (start_date, end_date) = local_bounds(timezone, first, last);
        let report = self
            .sources
            .analytics
            .monthly_report(
                ReportRequest {
                    start_date,
                    end_date,
                    account_ids: None,
                    category_ids: None,
                },
                timezone,
                base_currency,
            )
            .await?;
        let categories = self
            .sources
            .taxonomy_service
            .get_taxonomy(SPENDING_TAXONOMY)
            .map_err(|e| anyhow!(e.to_string()))?
            .map(|taxonomy| taxonomy.categories)
            .unwrap_or_default();
        let parents: HashMap<&str, Option<&str>> = categories
            .iter()
            .map(|c| (c.id.as_str(), c.parent_id.as_deref()))
            .collect();
        let names: HashMap<String, String> = categories
            .iter()
            .filter(|c| c.parent_id.is_none())
            .map(|c| (c.id.clone(), c.name.clone()))
            .collect();
        // A subcategory counts in its top category, as the Spending tab groups them.
        let root = |id: &str| -> Option<String> {
            let mut current = id;
            for _ in 0..16 {
                match parents.get(current)? {
                    Some(parent) => current = parent,
                    None => return Some(current.to_string()),
                }
            }
            None
        };
        let mut by_month: BTreeMap<String, HashMap<String, f64>> = BTreeMap::new();
        for bucket in &report.by_day_by_category {
            if bucket.taxonomy_id != SPENDING_TAXONOMY || bucket.date.len() < 7 {
                continue;
            }
            let Some(category) = root(&bucket.category_id) else {
                continue;
            };
            *by_month
                .entry(bucket.date[..7].to_string())
                .or_default()
                .entry(category)
                .or_default() += bucket.amount;
        }
        Ok(checks::unusual_spending_alerts(
            &by_month,
            &names,
            today,
            &settings.unusual_spending,
            &report.base_currency,
        ))
    }

    /// The spending accounts' debits, as the Spending report classifies them.
    async fn large_debits(
        &self,
        settings: &AlertSettings,
        timezone: &str,
        today: NaiveDate,
    ) -> Result<Vec<Alert>> {
        let spending = self.sources.spending_settings.get().await?;
        if !spending.enabled || spending.account_ids.is_empty() {
            return Ok(vec![]);
        }
        let accounts = self
            .sources
            .account_repo
            .list(None, Some(false), Some(&spending.account_ids))
            .map_err(|e| anyhow!(e.to_string()))?;
        let accounts: HashMap<String, (String, String)> = accounts
            .into_iter()
            .filter(|a| account_supports_purpose(&a.account_type, AccountPurpose::Spending))
            .map(|a| (a.id, (a.name, a.account_type)))
            .collect();
        let ids: Vec<String> = accounts.keys().cloned().collect();
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let since = today - Duration::days(HISTORY_DAYS);
        let activities = self
            .sources
            .activity_repo
            .get_activities_by_account_ids(&ids)
            .map_err(|e| anyhow!(e.to_string()))?;
        let debits: Vec<Debit> = activities
            .iter()
            .filter(|a| a.is_posted())
            .filter_map(|a| {
                let (name, account_type) = accounts.get(&a.account_id)?;
                if classify_activity(a, account_type) != SpendingClassification::Expense {
                    return None;
                }
                let day = activity_date_in_user_timezone(a.activity_date, timezone);
                let amount = decimal_to_f64(activity_abs_amount(a));
                (day >= since && amount > 0.0).then(|| Debit {
                    activity_id: a.id.clone(),
                    account_id: a.account_id.clone(),
                    account_name: name.clone(),
                    day,
                    amount,
                    currency: a.currency.clone(),
                    label: a.notes.clone(),
                })
            })
            .collect();
        Ok(checks::large_debit_alerts(
            &debits,
            today,
            &settings.large_debit,
        ))
    }

    /// The goal insights of the savings goals; retirement goals are left out, their
    /// status needing the plan's simulations.
    async fn goals(&self, today: NaiveDate) -> Result<Vec<Alert>> {
        let service = self.sources.goal_service.as_ref();
        let insights = compute_savings_goals_insights(service, today)
            .await
            .map_err(|e| anyhow!(e.to_string()))?;
        let titles: HashMap<String, String> = service
            .get_goals()
            .map_err(|e| anyhow!(e.to_string()))?
            .into_iter()
            .map(|goal| (goal.id, goal.title))
            .collect();
        let states: Vec<GoalState> = insights
            .goals
            .iter()
            .map(|insight| GoalState {
                goal_id: insight.goal_id.clone(),
                title: titles
                    .get(&insight.goal_id)
                    .cloned()
                    .unwrap_or_else(|| insight.goal_id.clone()),
                compromised: insight.status == GoalProgressStatus::Compromised,
                past_due: insight.status_reason == GoalStatusReason::PastDue,
                projected_ratio: insight.projected_ratio,
            })
            .collect();
        Ok(checks::goal_alerts(&states))
    }

    /// The contribution limits of the year, as their page computes what was deposited.
    async fn envelopes(
        &self,
        settings: &AlertSettings,
        base_currency: &str,
        today: NaiveDate,
    ) -> Result<Vec<Alert>> {
        let limits = self
            .sources
            .limits_service
            .get_contribution_limits()
            .map_err(|e| anyhow!(e.to_string()))?;
        let mut uses = Vec::new();
        for limit in limits
            .into_iter()
            .filter(|limit| limit.contribution_year == today.year())
        {
            let deposits = self
                .sources
                .limits_service
                .calculate_deposits_for_contribution_limit(&limit.id, base_currency)
                .map_err(|e| anyhow!(e.to_string()))?;
            uses.push(EnvelopeUse {
                limit_id: limit.id,
                name: limit.group_name,
                year: limit.contribution_year,
                limit: limit.limit_amount,
                used: deposits.total.to_f64().unwrap_or(0.0),
            });
        }
        Ok(checks::envelope_alerts(
            &uses,
            &settings.envelopes,
            base_currency,
        ))
    }

    /// The look-through exposure's lines, all the portfolio's accounts together.
    async fn concentration(
        &self,
        settings: &AlertSettings,
        base_currency: &str,
    ) -> Result<Vec<Alert>> {
        let scope = self
            .sources
            .portfolio_service
            .resolve_account_scope_for_purpose(
                &AccountScope::All,
                base_currency,
                AccountPurpose::Holdings,
            )
            .map_err(|e| anyhow!(e.to_string()))?;
        if scope.account_ids.is_empty() {
            return Ok(vec![]);
        }
        let exposure = self
            .sources
            .allocation_service
            .get_look_through_exposure(&scope.account_ids, base_currency, &scope.scope_id)
            .await
            .map_err(|e| anyhow!(e.to_string()))?;
        let lines: Vec<Line> = exposure
            .assets
            .iter()
            .map(|asset| Line {
                asset_id: asset.asset_id.clone(),
                symbol: asset.symbol.clone(),
                name: asset.name.clone(),
                value: asset.value.to_f64().unwrap_or(0.0),
            })
            .collect();
        Ok(checks::concentration_alerts(
            &lines,
            exposure.total_value.to_f64().unwrap_or(0.0),
            &settings.concentration,
        ))
    }

    /// Each open account's activities and the balances or holdings entered for it.
    async fn stale_accounts(
        &self,
        settings: &AlertSettings,
        timezone: &str,
        today: NaiveDate,
    ) -> Result<Vec<Alert>> {
        let accounts = self
            .sources
            .account_repo
            .list(Some(true), Some(false), None)
            .map_err(|e| anyhow!(e.to_string()))?;
        if accounts.is_empty() {
            return Ok(vec![]);
        }
        let ids: Vec<String> = accounts.iter().map(|a| a.id.clone()).collect();
        let since = today - Duration::days(HISTORY_DAYS);
        let mut days: HashMap<String, Vec<NaiveDate>> = HashMap::new();
        for activity in self
            .sources
            .activity_repo
            .get_activities_by_account_ids(&ids)
            .map_err(|e| anyhow!(e.to_string()))?
        {
            let day = activity_date_in_user_timezone(activity.activity_date, timezone);
            if day >= since && day <= today {
                days.entry(activity.account_id).or_default().push(day);
            }
        }
        for id in &ids {
            let snapshots = self
                .sources
                .snapshot_repo
                .get_snapshot_metadata_by_account(id, Some(since), Some(today))
                .map_err(|e| anyhow!(e.to_string()))?;
            for snapshot in snapshots
                .into_iter()
                .filter(|s| s.source != CALCULATED_SNAPSHOT_SOURCE)
            {
                if let Ok(day) = NaiveDate::parse_from_str(&snapshot.snapshot_date, "%Y-%m-%d") {
                    days.entry(id.clone()).or_default().push(day);
                }
            }
        }
        let updates: Vec<AccountUpdates> = accounts
            .into_iter()
            .filter_map(|account| {
                let days = days.remove(&account.id)?;
                Some(AccountUpdates {
                    account_id: account.id,
                    name: account.name,
                    days,
                })
            })
            .collect();
        Ok(checks::stale_account_alerts(
            &updates,
            today,
            &settings.stale_accounts,
        ))
    }
}

fn assemble(
    computed_at: DateTime<Utc>,
    base_currency: &str,
    alerts: Vec<Alert>,
    unavailable: Vec<AlertKind>,
    dismissals: &AlertDismissals,
) -> AlertsReport {
    let (alerts, dismissed) = checks::split_dismissed(alerts, dismissals);
    AlertsReport {
        computed_at,
        base_currency: base_currency.to_string(),
        counts: AlertCounts::of(&alerts),
        alerts,
        dismissed,
        unavailable,
    }
}

/// The first day of the month `delta` months from `day`'s.
fn first_of_month(day: NaiveDate, delta: i32) -> NaiveDate {
    let index = day.year() * 12 + day.month0() as i32 + delta;
    NaiveDate::from_ymd_opt(index.div_euclid(12), index.rem_euclid(12) as u32 + 1, 1)
        .expect("the first of a month is a valid date")
}

/// The first instant of `first` and the last of `last`, local days, as RFC3339: the bounds
/// the reports take.
fn local_bounds(timezone: &str, first: NaiveDate, last: NaiveDate) -> (String, String) {
    let tz = parse_user_timezone_or_default(timezone);
    let instant = |day: NaiveDate, time: NaiveTime| {
        tz.from_local_datetime(&day.and_time(time))
            .earliest()
            .map(|local| local.with_timezone(&Utc))
            .unwrap_or_else(|| day.and_time(time).and_utc())
            .to_rfc3339()
    };
    (
        instant(first, NaiveTime::MIN),
        instant(
            last,
            NaiveTime::from_hms_opt(23, 59, 59).expect("a valid time"),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct MemorySettings(Mutex<HashMap<String, String>>);

    #[async_trait::async_trait]
    impl SpendingSettingsRepositoryTrait for MemorySettings {
        async fn get_setting(&self, key: &str) -> Result<Option<String>> {
            Ok(self.0.lock().unwrap().get(key).cloned())
        }
        async fn set_setting(&self, key: &str, value: &str) -> Result<()> {
            self.0
                .lock()
                .unwrap()
                .insert(key.to_string(), value.to_string());
            Ok(())
        }
        async fn set_settings(&self, values: Vec<(String, String)>) -> Result<()> {
            self.0.lock().unwrap().extend(values);
            Ok(())
        }
    }

    #[tokio::test]
    async fn settings_default_then_round_trip_in_range() {
        let repo = Arc::new(MemorySettings::default());
        let store = AlertStore::new(repo.clone());
        assert_eq!(store.settings().await.unwrap(), AlertSettings::default());
        let mut settings = AlertSettings::default();
        settings.concentration.percent = 300.0;
        settings.large_debit.enabled = false;
        store.save_settings(&settings.sanitized()).await.unwrap();
        let read = store.settings().await.unwrap();
        assert_eq!(read.concentration.percent, 100.0);
        assert!(!read.large_debit.enabled);
        // A partial or old value keeps the defaults of what it lacks.
        repo.set_setting(SETTING_KEY_SETTINGS, r#"{"envelopes":{"enabled":false}}"#)
            .await
            .unwrap();
        let read = store.settings().await.unwrap();
        assert!(!read.envelopes.enabled);
        assert_eq!(read.envelopes.percent, 90.0);
        assert_eq!(read.concentration.percent, 20.0);
        // Unreadable: the defaults.
        repo.set_setting(SETTING_KEY_SETTINGS, "not json")
            .await
            .unwrap();
        assert_eq!(store.settings().await.unwrap(), AlertSettings::default());
    }

    #[tokio::test]
    async fn dismissals_round_trip() {
        let store = AlertStore::new(Arc::new(MemorySettings::default()));
        assert!(store.dismissals().await.unwrap().is_empty());
        let mut dismissals = AlertDismissals::new();
        dismissals.insert(
            "concentration:a".into(),
            AlertDismissal {
                watch_value: 25.0,
                dismissed_at: Utc::now(),
            },
        );
        store.save_dismissals(&dismissals).await.unwrap();
        assert_eq!(store.dismissals().await.unwrap(), dismissals);
    }

    #[test]
    fn local_bounds_cover_whole_local_days() {
        let (start, end) = local_bounds(
            "Europe/Paris",
            NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 1, 31).unwrap(),
        );
        assert_eq!(start, "2025-12-31T23:00:00+00:00");
        assert_eq!(end, "2026-01-31T22:59:59+00:00");
        assert_eq!(
            first_of_month(NaiveDate::from_ymd_opt(2026, 1, 15).unwrap(), -13),
            NaiveDate::from_ymd_opt(2024, 12, 1).unwrap()
        );
    }
}
