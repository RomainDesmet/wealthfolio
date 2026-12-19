use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration as StdDuration, Instant};

use anyhow::{anyhow, Result};
use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, TimeZone, Utc};
use rust_decimal::prelude::ToPrimitive;
use tokio::sync::OnceCell;
use wealthfolio_core::accounts::{AccountPurpose, AccountRepositoryTrait};
use wealthfolio_core::activities::ActivityRepositoryTrait;
use wealthfolio_core::envelopes::{
    AccountEnvelopeOverview, CeilingBasis, CeilingNote, EnvelopeServiceTrait,
};
use wealthfolio_core::goals::goal_insights::{
    compute_savings_goals_insights, GOAL_TYPE_EMERGENCY_FUND, GOAL_TYPE_RETIREMENT,
};
use wealthfolio_core::goals::{GoalServiceTrait, GoalStatusReason};
use wealthfolio_core::planning::GoalProgressStatus;
use wealthfolio_core::portfolio::allocation::{AllocationServiceTrait, ExposureAssetKind};
use wealthfolio_core::portfolio::snapshot::SnapshotRepositoryTrait;
use wealthfolio_core::portfolios::{AccountScope, PortfolioServiceTrait};
use wealthfolio_core::taxonomies::TaxonomyServiceTrait;
use wealthfolio_core::utils::time_utils::{
    activity_date_in_user_timezone, parse_user_timezone_or_default, user_today,
};

use super::checks::{self, AccountUpdates, Debit, EnvelopeUse, GoalState, Line};
use super::freshness::AlertsFreshness;
use super::model::{
    Alert, AlertCounts, AlertDismissal, AlertDismissals, AlertKind, AlertSettings, AlertsReport,
};
use crate::analytics::model::ReportRequest;
use crate::analytics::service::AnalyticsService;
use crate::settings::{SpendingSettingsRepositoryTrait, SpendingSettingsService};
use crate::treasury::goal_spending::monthly_spending_from_report;
use crate::treasury::{TreasuryReport, TreasuryRequest, TreasuryService};

const SPENDING_TAXONOMY: &str = "spending_categories";
const SETTING_KEY_SETTINGS: &str = "alerts.settings";
const SETTING_KEY_DISMISSED: &str = "alerts.dismissed";
/// Computed alerts are reused this long: the Santé page and the badge ask often, the
/// figures behind them move slowly. A change to the data they read ends it sooner.
const CACHE_TTL: StdDuration = StdDuration::from_secs(5 * 60);
/// The badge never computes itself; it starts a computation in the background at most
/// this often.
const BACKGROUND_EVERY: StdDuration = StdDuration::from_secs(5 * 60);
/// The debits a usual large debit is read from: the year before the window, and the
/// window (31 days at most): thirteen months.
const DEBIT_READ_DAYS: i64 = 365 + 31;
/// The updates a stale account is read from: the year an account may stay silent before
/// it counts as closed, and the year before its last update that shows its rhythm.
const UPDATE_READ_DAYS: i64 = checks::STALE_CLOSED_DAYS + 366;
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
    pub envelope_service: Arc<dyn EnvelopeServiceTrait>,
    pub portfolio_service: Arc<dyn PortfolioServiceTrait>,
    pub allocation_service: Arc<dyn AllocationServiceTrait>,
    /// Shared with the host's event sink: a change to the data ends the cache.
    pub freshness: Arc<AlertsFreshness>,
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

/// One computation, check by check.
#[derive(Clone)]
struct CachedAlerts {
    at: Instant,
    generation: u64,
    computed_at: DateTime<Utc>,
    timezone: String,
    base_currency: String,
    /// The alerts of each check that ran; a check turned off has none.
    by_kind: BTreeMap<AlertKind, Vec<Alert>>,
    /// Checks whose data failed to load: computed again at the next read.
    unavailable: Vec<AlertKind>,
}

impl CachedAlerts {
    fn same_scope(&self, timezone: &str, base_currency: &str) -> bool {
        self.timezone == timezone && self.base_currency == base_currency
    }

    /// Young enough and computed since the last change to the data.
    fn is_fresh(&self, generation: u64, now: Instant) -> bool {
        self.generation == generation && now.duration_since(self.at) < CACHE_TTL
    }

    fn snapshot(&self) -> Snapshot {
        let mut alerts: Vec<Alert> = self.by_kind.values().flatten().cloned().collect();
        checks::sort_alerts(&mut alerts);
        Snapshot {
            computed_at: self.computed_at,
            alerts,
            unavailable: self.unavailable.clone(),
        }
    }
}

struct Snapshot {
    computed_at: DateTime<Utc>,
    alerts: Vec<Alert>,
    unavailable: Vec<AlertKind>,
}

/// What a read accepts from the cache.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Need {
    /// Fresh alerts, every check run; computes what is missing.
    Fresh,
    /// Compute everything again.
    Refresh,
    /// Any alerts of the same scope, however old (a dismissal acts on what is shown).
    Shown,
}

/// What the cache holds for a read: use it, compute some checks, or compute everything.
#[derive(Debug, PartialEq, Eq)]
enum Plan {
    Use,
    Compute(Vec<AlertKind>),
}

fn plan(
    cached: Option<&CachedAlerts>,
    need: Need,
    generation: u64,
    now: Instant,
    timezone: &str,
    base_currency: &str,
) -> Plan {
    let every = || Plan::Compute(AlertKind::ALL.to_vec());
    let Some(cached) = cached.filter(|c| c.same_scope(timezone, base_currency)) else {
        return every();
    };
    match need {
        Need::Refresh => every(),
        Need::Shown => Plan::Use,
        Need::Fresh if !cached.is_fresh(generation, now) => every(),
        // A check that could not run is not kept: it runs again now.
        Need::Fresh if !cached.unavailable.is_empty() => Plan::Compute(cached.unavailable.clone()),
        Need::Fresh => Plan::Use,
    }
}

/// Finary-like alerts for the Health Center: figures the other screens compute, read on
/// demand when the Santé page asks, kept a few minutes or until the data changes. The
/// badge only reads what was computed. Nothing is scheduled and nothing is sent anywhere.
pub struct AlertsService {
    sources: AlertSources,
    store: AlertStore,
    /// Held only to read or replace the computation, never while computing.
    cache: StdMutex<Option<CachedAlerts>>,
    /// One computation at a time: the page and the badge asking together compute once.
    compute_lock: tokio::sync::Mutex<()>,
    /// One dismissal or settings change at a time: each reads, merges and writes.
    write_lock: tokio::sync::Mutex<()>,
    /// The badge's background computations, a few minutes apart.
    background: BackgroundThrottle,
}

/// Lets a background computation start at most every [`BACKGROUND_EVERY`].
#[derive(Default)]
struct BackgroundThrottle(StdMutex<Option<Instant>>);

impl BackgroundThrottle {
    fn may_start(&self, now: Instant) -> bool {
        let mut last = self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if last.is_some_and(|at| now.duration_since(at) < BACKGROUND_EVERY) {
            return false;
        }
        *last = Some(now);
        true
    }
}

impl AlertsService {
    pub fn new(sources: AlertSources) -> Self {
        let store = AlertStore::new(sources.settings_repo.clone());
        Self {
            sources,
            store,
            cache: StdMutex::new(None),
            compute_lock: tokio::sync::Mutex::new(()),
            write_lock: tokio::sync::Mutex::new(()),
            background: BackgroundThrottle::default(),
        }
    }

    /// The data the alerts read changed: the next read computes them again.
    pub fn invalidate(&self) {
        self.sources.freshness.invalidate();
    }

    pub async fn settings(&self) -> Result<AlertSettings> {
        self.store.settings().await
    }

    /// Replaces the settings (brought into their ranges) and forgets the computed alerts.
    pub async fn update_settings(&self, settings: AlertSettings) -> Result<AlertSettings> {
        let _one_at_a_time = self.write_lock.lock().await;
        let settings = settings.sanitized();
        self.store.save_settings(&settings).await?;
        self.invalidate();
        Ok(settings)
    }

    /// The alerts of the moment; `refresh` computes them all again instead of reusing the
    /// ones computed in the last minutes.
    pub async fn report(
        &self,
        timezone: &str,
        base_currency: &str,
        refresh: bool,
    ) -> Result<AlertsReport> {
        let need = if refresh { Need::Refresh } else { Need::Fresh };
        let snapshot = self.snapshot(timezone, base_currency, need).await?;
        let dismissals = self.store.dismissals().await?;
        Ok(assemble(snapshot, base_currency, &dismissals, false))
    }

    /// The badge's read: what was computed, never a computation. When there is nothing
    /// fresh, a computation starts in the background, at most every few minutes; with
    /// nothing computed yet the report is empty and `pending`.
    pub async fn cached_report(
        self: &Arc<Self>,
        timezone: &str,
        base_currency: &str,
    ) -> Result<AlertsReport> {
        let now = Instant::now();
        let generation = self.sources.freshness.generation();
        let cached = self.cached(timezone, base_currency);
        if plan(
            cached.as_ref(),
            Need::Fresh,
            generation,
            now,
            timezone,
            base_currency,
        ) != Plan::Use
            && self.background.may_start(now)
        {
            let this = Arc::clone(self);
            let (timezone, base_currency) = (timezone.to_string(), base_currency.to_string());
            tokio::spawn(async move {
                if let Err(error) = this.snapshot(&timezone, &base_currency, Need::Fresh).await {
                    log::warn!("Background alerts computation failed: {error}");
                }
            });
        }
        let dismissals = self.store.dismissals().await?;
        Ok(match cached {
            Some(cached) => assemble(cached.snapshot(), base_currency, &dismissals, false),
            None => assemble(
                Snapshot {
                    computed_at: Utc::now(),
                    alerts: vec![],
                    unavailable: vec![],
                },
                base_currency,
                &dismissals,
                true,
            ),
        })
    }

    /// Hides the alert until it gets materially worse, rises in severity or changes
    /// wording. Acts on the alerts shown: never waits for a computation when there are.
    pub async fn dismiss(
        &self,
        alert_id: &str,
        timezone: &str,
        base_currency: &str,
    ) -> Result<AlertsReport> {
        let snapshot = self.snapshot(timezone, base_currency, Need::Shown).await?;
        let alert = snapshot
            .alerts
            .iter()
            .find(|alert| alert.id == alert_id)
            .ok_or_else(|| anyhow!("No current alert has this id"))?;
        let settings = self.store.settings().await?;
        let _one_at_a_time = self.write_lock.lock().await;
        let mut dismissals = self.store.dismissals().await?;
        let now = Utc::now();
        dismissals.insert(
            alert.id.clone(),
            AlertDismissal {
                watch_value: alert.watch_value,
                severity: alert.severity,
                code: alert.code.clone(),
                dismissed_at: now,
                seen_at: now,
            },
        );
        checks::prune_dismissals(
            &mut dismissals,
            &snapshot.alerts,
            &settings,
            &snapshot.unavailable,
            now,
        );
        self.store.save_dismissals(&dismissals).await?;
        Ok(assemble(snapshot, base_currency, &dismissals, false))
    }

    /// Shows a dismissed alert again.
    pub async fn restore(
        &self,
        alert_id: &str,
        timezone: &str,
        base_currency: &str,
    ) -> Result<AlertsReport> {
        let snapshot = self.snapshot(timezone, base_currency, Need::Shown).await?;
        let _one_at_a_time = self.write_lock.lock().await;
        let mut dismissals = self.store.dismissals().await?;
        if dismissals.remove(alert_id).is_some() {
            self.store.save_dismissals(&dismissals).await?;
        }
        Ok(assemble(snapshot, base_currency, &dismissals, false))
    }

    fn cached(&self, timezone: &str, base_currency: &str) -> Option<CachedAlerts> {
        self.cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .filter(|cached| cached.same_scope(timezone, base_currency))
            .cloned()
    }

    /// The alerts as `need` accepts them, computing what the cache lacks. The cache's lock
    /// is never held while computing.
    async fn snapshot(&self, timezone: &str, base_currency: &str, need: Need) -> Result<Snapshot> {
        let read_plan = |need: Need| {
            let cached = self.cached(timezone, base_currency);
            let plan = plan(
                cached.as_ref(),
                need,
                self.sources.freshness.generation(),
                Instant::now(),
                timezone,
                base_currency,
            );
            (cached, plan)
        };
        if let (Some(cached), Plan::Use) = read_plan(need) {
            return Ok(cached.snapshot());
        }
        let computing = self.compute_lock.lock().await;
        // Another read may have computed while this one waited.
        let (cached, plan) = read_plan(need);
        let kinds = match (&cached, plan) {
            (Some(cached), Plan::Use) => return Ok(cached.snapshot()),
            (_, Plan::Use) => AlertKind::ALL.to_vec(),
            (_, Plan::Compute(kinds)) => kinds,
        };
        let partial = kinds.len() < AlertKind::ALL.len();
        let generation = self.sources.freshness.generation();
        let settings = self.store.settings().await?;
        let (by_kind, unavailable) = self
            .compute(&settings, &kinds, timezone, base_currency)
            .await;
        let fresh = match cached.filter(|_| partial) {
            // The checks that ran again join the ones kept.
            Some(mut kept) => {
                for kind in &kinds {
                    kept.by_kind.remove(kind);
                }
                kept.by_kind.extend(by_kind);
                kept.unavailable = unavailable;
                kept
            }
            None => CachedAlerts {
                at: Instant::now(),
                generation,
                computed_at: Utc::now(),
                timezone: timezone.to_string(),
                base_currency: base_currency.to_string(),
                by_kind,
                unavailable,
            },
        };
        let snapshot = fresh.snapshot();
        *self
            .cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(fresh);
        drop(computing);
        self.mark_seen(&snapshot.alerts).await;
        Ok(snapshot)
    }

    /// The dismissed alerts this computation found are still around.
    async fn mark_seen(&self, alerts: &[Alert]) {
        let _one_at_a_time = self.write_lock.lock().await;
        let result = async {
            let mut dismissals = self.store.dismissals().await?;
            if checks::touch_seen(&mut dismissals, alerts, Utc::now()) {
                self.store.save_dismissals(&dismissals).await?;
            }
            anyhow::Ok(())
        }
        .await;
        if let Err(error) = result {
            log::warn!("Could not mark the dismissed alerts as seen: {error}");
        }
    }

    /// The enabled checks among `kinds`; one whose data fails to load is reported
    /// unavailable, the others still run. Low balance and the goals share one Treasury
    /// report.
    async fn compute(
        &self,
        settings: &AlertSettings,
        kinds: &[AlertKind],
        timezone: &str,
        base_currency: &str,
    ) -> (BTreeMap<AlertKind, Vec<Alert>>, Vec<AlertKind>) {
        let today = user_today(parse_user_timezone_or_default(timezone));
        let treasury = OnceCell::new();
        let runs = |kind: AlertKind| kinds.contains(&kind) && settings.is_enabled(kind);
        let (low_balance, unusual, large_debit, goals, envelopes, concentration, stale) = futures::join!(
            self.when(
                runs(AlertKind::LowBalance),
                self.low_balance(settings, &treasury, timezone, base_currency, today)
            ),
            self.when(
                runs(AlertKind::UnusualSpending),
                self.unusual_spending(settings, timezone, base_currency, today)
            ),
            self.when(
                runs(AlertKind::LargeDebit),
                self.large_debits(settings, timezone, today)
            ),
            self.when(
                runs(AlertKind::GoalCompromised),
                self.goals(&treasury, timezone, base_currency, today)
            ),
            self.when(
                runs(AlertKind::EnvelopeNearlyFull),
                self.envelopes(settings)
            ),
            self.when(
                runs(AlertKind::Concentration),
                self.concentration(settings, base_currency)
            ),
            self.when(
                runs(AlertKind::StaleAccount),
                self.stale_accounts(settings, timezone, today)
            ),
        );
        let mut by_kind = BTreeMap::new();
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
                Some(Ok(found)) => {
                    by_kind.insert(kind, found);
                }
                Some(Err(error)) => {
                    log::warn!("Alert check {} unavailable: {error}", kind.as_str());
                    unavailable.push(kind);
                }
                None => {}
            }
        }
        (by_kind, unavailable)
    }

    /// Runs `check` only when asked.
    async fn when(
        &self,
        run: bool,
        check: impl std::future::Future<Output = Result<Vec<Alert>>>,
    ) -> Option<Result<Vec<Alert>>> {
        if run {
            Some(check.await)
        } else {
            None
        }
    }

    /// Today's Treasury report, read once for every check that needs it.
    async fn treasury_report<'a>(
        &self,
        cell: &'a OnceCell<std::result::Result<TreasuryReport, String>>,
        timezone: &str,
        base_currency: &str,
        today: NaiveDate,
    ) -> Result<&'a TreasuryReport> {
        cell.get_or_init(|| async {
            let (start_date, end_date) = local_bounds(timezone, today, today);
            self.sources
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
                .await
                .map_err(|error| error.to_string())
        })
        .await
        .as_ref()
        .map_err(|error| anyhow!(error.clone()))
    }

    /// The Treasury tab's forecast, its band included.
    async fn low_balance(
        &self,
        settings: &AlertSettings,
        treasury: &OnceCell<std::result::Result<TreasuryReport, String>>,
        timezone: &str,
        base_currency: &str,
        today: NaiveDate,
    ) -> Result<Vec<Alert>> {
        let report = self
            .treasury_report(treasury, timezone, base_currency, today)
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
            report,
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
        let taxonomy_service = self.sources.taxonomy_service.clone();
        let categories = tokio::task::spawn_blocking(move || {
            taxonomy_service
                .get_taxonomy(SPENDING_TAXONOMY)
                .map_err(|e| anyhow!(e.to_string()))
        })
        .await??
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

    /// The spending accounts' debits of the last thirteen months, as the Spending report
    /// counts them (excluded categories, transfers and split portions alike), each in its
    /// account's currency.
    async fn large_debits(
        &self,
        settings: &AlertSettings,
        timezone: &str,
        today: NaiveDate,
    ) -> Result<Vec<Alert>> {
        let (start, end) = local_bounds(timezone, today - Duration::days(DEBIT_READ_DAYS), today);
        let start = DateTime::parse_from_rfc3339(&start)?.with_timezone(&Utc);
        let end = DateTime::parse_from_rfc3339(&end)?.with_timezone(&Utc);
        let debits: Vec<Debit> = self
            .sources
            .analytics
            .spending_debits(start, end, timezone)
            .await?
            .into_iter()
            .map(|debit| Debit {
                activity_id: debit.activity_id,
                account_id: debit.account_id,
                account_name: debit.account_name,
                day: debit.day,
                amount: debit.amount,
                currency: debit.currency,
                label: debit.label,
            })
            .collect();
        Ok(checks::large_debit_alerts(
            &debits,
            today,
            &settings.large_debit,
        ))
    }

    /// The goal insights of the savings goals; retirement goals are left out, their
    /// status needing the plan's simulations. An emergency fund is sized from the Treasury
    /// report the low balance reads; without one, no report is read.
    async fn goals(
        &self,
        treasury: &OnceCell<std::result::Result<TreasuryReport, String>>,
        timezone: &str,
        base_currency: &str,
        today: NaiveDate,
    ) -> Result<Vec<Alert>> {
        let service = self.sources.goal_service.clone();
        let goals = tokio::task::spawn_blocking(move || {
            service.get_goals().map_err(|e| anyhow!(e.to_string()))
        })
        .await??;
        let has_emergency_fund = goals.iter().any(|goal| {
            goal.goal_type == GOAL_TYPE_EMERGENCY_FUND && goal.status_lifecycle == "active"
        });
        if !goals
            .iter()
            .any(|goal| goal.goal_type != GOAL_TYPE_RETIREMENT && goal.status_lifecycle == "active")
        {
            return Ok(vec![]);
        }
        let spending = if has_emergency_fund {
            monthly_spending_from_report(
                self.treasury_report(treasury, timezone, base_currency, today)
                    .await?,
            )
        } else {
            None
        };
        let insights =
            compute_savings_goals_insights(self.sources.goal_service.as_ref(), today, spending)
                .await
                .map_err(|e| anyhow!(e.to_string()))?;
        let titles: HashMap<String, String> = goals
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

    /// The envelopes page's versements ceilings.
    async fn envelopes(&self, settings: &AlertSettings) -> Result<Vec<Alert>> {
        let service = self.sources.envelope_service.clone();
        let overviews = tokio::task::spawn_blocking(move || {
            service.get_overviews().map_err(|e| anyhow!(e.to_string()))
        })
        .await??;
        let uses: Vec<EnvelopeUse> = overviews.iter().filter_map(envelope_use).collect();
        Ok(checks::envelope_alerts(&uses, &settings.envelopes))
    }

    /// The stocks and crypto-assets held directly, against the whole invested portfolio.
    async fn concentration(
        &self,
        settings: &AlertSettings,
        base_currency: &str,
    ) -> Result<Vec<Alert>> {
        let portfolio_service = self.sources.portfolio_service.clone();
        let currency = base_currency.to_string();
        let scope = tokio::task::spawn_blocking(move || {
            portfolio_service
                .resolve_account_scope_for_purpose(
                    &AccountScope::All,
                    &currency,
                    AccountPurpose::Holdings,
                )
                .map_err(|e| anyhow!(e.to_string()))
        })
        .await??;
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
                direct: matches!(
                    asset.kind,
                    ExposureAssetKind::Stock | ExposureAssetKind::Crypto
                ),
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
        let since = today - Duration::days(UPDATE_READ_DAYS);
        let (start, end) = local_bounds(timezone, since, today);
        let start = DateTime::parse_from_rfc3339(&start)?.with_timezone(&Utc);
        let end = DateTime::parse_from_rfc3339(&end)?.with_timezone(&Utc);
        let account_repo = self.sources.account_repo.clone();
        let activity_repo = self.sources.activity_repo.clone();
        let snapshot_repo = self.sources.snapshot_repo.clone();
        let timezone = timezone.to_string();
        // The repositories are synchronous: read them off the async workers.
        let updates = tokio::task::spawn_blocking(move || -> Result<Vec<AccountUpdates>> {
            let accounts = account_repo
                .list(Some(true), Some(false), None)
                .map_err(|e| anyhow!(e.to_string()))?;
            if accounts.is_empty() {
                return Ok(vec![]);
            }
            let ids: Vec<String> = accounts.iter().map(|a| a.id.clone()).collect();
            let mut days: HashMap<String, Vec<NaiveDate>> = HashMap::new();
            for activity in activity_repo
                .get_activities_by_account_ids_in_date_range(&ids, start, end)
                .map_err(|e| anyhow!(e.to_string()))?
            {
                let day = activity_date_in_user_timezone(activity.activity_date, &timezone);
                days.entry(activity.account_id).or_default().push(day);
            }
            for id in &ids {
                let snapshots = snapshot_repo
                    .get_snapshot_metadata_by_account(id, Some(since), Some(today))
                    .map_err(|e| anyhow!(e.to_string()))?;
                for snapshot in snapshots
                    .into_iter()
                    .filter(|s| s.source != CALCULATED_SNAPSHOT_SOURCE)
                {
                    if let Ok(day) = NaiveDate::parse_from_str(&snapshot.snapshot_date, "%Y-%m-%d")
                    {
                        days.entry(id.clone()).or_default().push(day);
                    }
                }
            }
            Ok(accounts
                .into_iter()
                .filter_map(|account| {
                    let days = days.remove(&account.id)?;
                    Some(AccountUpdates {
                        account_id: account.id,
                        name: account.name,
                        days,
                    })
                })
                .collect())
        })
        .await??;
        Ok(checks::stale_account_alerts(
            &updates,
            today,
            &settings.stale_accounts,
        ))
    }
}

/// An envelope's versements ceiling as the alert reads it. `None` for a balance ceiling
/// (a full livret is normal), an envelope without a ceiling, or one whose versements
/// cannot be measured.
fn envelope_use(overview: &AccountEnvelopeOverview) -> Option<EnvelopeUse> {
    let fill = overview.fill.as_ref()?;
    if fill.basis != CeilingBasis::Deposits {
        return None;
    }
    let used = fill.used?.to_f64()?;
    let ceiling = fill.ceiling.to_f64()?;
    let remaining = fill
        .remaining
        .and_then(|remaining| remaining.to_f64())
        .unwrap_or((ceiling - used).max(0.0));
    let shared = fill
        .shared_ceiling
        .as_ref()
        .filter(|_| fill.notes.contains(&CeilingNote::SharedCeilingLimits))
        .and_then(|shared| Some((shared.ceiling.to_f64()?, shared.used.to_f64()?)));
    Some(EnvelopeUse {
        account_id: overview.account.id.clone(),
        name: overview.account.name.clone(),
        ceiling,
        used,
        remaining,
        shared,
        currency: fill.currency.clone(),
    })
}

fn assemble(
    snapshot: Snapshot,
    base_currency: &str,
    dismissals: &AlertDismissals,
    pending: bool,
) -> AlertsReport {
    let (alerts, dismissed) = checks::split_dismissed(snapshot.alerts, dismissals);
    AlertsReport {
        computed_at: snapshot.computed_at,
        base_currency: base_currency.to_string(),
        counts: AlertCounts::of(&alerts),
        alerts,
        dismissed,
        unavailable: snapshot.unavailable,
        pending,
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
                severity: crate::alerts::AlertSeverity::Info,
                code: "above_share".into(),
                dismissed_at: Utc::now(),
                seen_at: Utc::now(),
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

    fn cached(generation: u64, unavailable: Vec<AlertKind>) -> CachedAlerts {
        CachedAlerts {
            at: Instant::now(),
            generation,
            computed_at: Utc::now(),
            timezone: "Europe/Paris".into(),
            base_currency: "EUR".into(),
            by_kind: BTreeMap::new(),
            unavailable,
        }
    }

    #[test]
    fn a_computation_with_an_unavailable_check_runs_that_check_again() {
        let now = Instant::now() + StdDuration::from_secs(1);
        let plan_of = |cached: &CachedAlerts, need: Need, generation: u64, now: Instant| {
            plan(Some(cached), need, generation, now, "Europe/Paris", "EUR")
        };
        let complete = cached(3, vec![]);
        assert_eq!(plan_of(&complete, Need::Fresh, 3, now), Plan::Use);
        // One check failed: only it runs again, the others are kept.
        let partial = cached(3, vec![AlertKind::Concentration]);
        assert_eq!(
            plan_of(&partial, Need::Fresh, 3, now),
            Plan::Compute(vec![AlertKind::Concentration])
        );
        // A dismissal acts on what is shown, failed check or not.
        assert_eq!(plan_of(&partial, Need::Shown, 3, now), Plan::Use);
    }

    #[test]
    fn a_change_to_the_data_or_the_scope_or_time_makes_the_cache_stale() {
        let every = Plan::Compute(AlertKind::ALL.to_vec());
        let complete = cached(3, vec![]);
        let now = complete.at + StdDuration::from_secs(1);
        // The data changed since (an activity, a goal, an envelope…).
        assert_eq!(
            plan(Some(&complete), Need::Fresh, 4, now, "Europe/Paris", "EUR"),
            every
        );
        // Shown alerts still answer a dismissal.
        assert_eq!(
            plan(Some(&complete), Need::Shown, 4, now, "Europe/Paris", "EUR"),
            Plan::Use
        );
        // Another base currency.
        assert_eq!(
            plan(Some(&complete), Need::Shown, 3, now, "Europe/Paris", "USD"),
            every
        );
        // Older than the few minutes.
        assert_eq!(
            plan(
                Some(&complete),
                Need::Fresh,
                3,
                complete.at + CACHE_TTL,
                "Europe/Paris",
                "EUR"
            ),
            every
        );
        assert_eq!(
            plan(
                Some(&complete),
                Need::Refresh,
                3,
                now,
                "Europe/Paris",
                "EUR"
            ),
            every
        );
        assert_eq!(
            plan(None, Need::Shown, 3, now, "Europe/Paris", "EUR"),
            every
        );
    }

    fn overview(fill: Option<wealthfolio_core::envelopes::CeilingFill>) -> AccountEnvelopeOverview {
        use wealthfolio_core::envelopes::EnvelopeAccountSummary;
        AccountEnvelopeOverview {
            account: EnvelopeAccountSummary {
                id: "acc".into(),
                name: "Envelope".into(),
                account_type: "SECURITIES".into(),
                currency: "EUR".into(),
                group: None,
                is_active: true,
            },
            envelope: None,
            suggestion: None,
            seniority: None,
            fill,
        }
    }

    fn fill(
        basis: CeilingBasis,
        used: Option<i64>,
        remaining: Option<i64>,
    ) -> wealthfolio_core::envelopes::CeilingFill {
        use rust_decimal::Decimal;
        use wealthfolio_core::envelopes::{CeilingFill, EnvelopeRuleKind};
        CeilingFill {
            kind: if basis == CeilingBasis::Deposits {
                EnvelopeRuleKind::DepositCeiling
            } else {
                EnvelopeRuleKind::BalanceCeiling
            },
            basis,
            ceiling: Decimal::from(150_000),
            currency: "EUR".into(),
            used: used.map(Decimal::from),
            remaining: remaining.map(Decimal::from),
            valued_on: None,
            shared_ceiling: None,
            shared_with_account_ids: vec![],
            counted_from: None,
            deposit_count: 3,
            baseline_amount: None,
            notes: vec![],
            rule_effective_from: NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
            rule_source_url: None,
        }
    }

    #[test]
    fn only_measured_versements_ceilings_are_read() {
        // A livret at its ceiling: normal, never an alert.
        assert!(envelope_use(&overview(Some(fill(
            CeilingBasis::Balance,
            Some(22_950),
            Some(0)
        ))))
        .is_none());
        // Versements unknown: nothing to say.
        assert!(envelope_use(&overview(Some(fill(CeilingBasis::Deposits, None, None)))).is_none());
        assert!(envelope_use(&overview(None)).is_none());
        let pea = envelope_use(&overview(Some(fill(
            CeilingBasis::Deposits,
            Some(140_000),
            Some(10_000),
        ))))
        .unwrap();
        assert_eq!(pea.account_id, "acc");
        assert_eq!(pea.used, 140_000.0);
        assert_eq!(pea.remaining, 10_000.0);
        assert_eq!(pea.currency, "EUR");
        assert!(pea.shared.is_none());
        // The shared PEA + PEA-PME ceiling counts only when it is the one that limits.
        let mut limited = fill(CeilingBasis::Deposits, Some(60_000), Some(15_000));
        limited.shared_ceiling = Some(wealthfolio_core::envelopes::SharedCeiling {
            ceiling: rust_decimal::Decimal::from(225_000),
            used: rust_decimal::Decimal::from(210_000),
        });
        let unlimited = envelope_use(&overview(Some(limited.clone()))).unwrap();
        assert!(unlimited.shared.is_none());
        limited.notes.push(CeilingNote::SharedCeilingLimits);
        let shared = envelope_use(&overview(Some(limited))).unwrap();
        assert_eq!(shared.shared, Some((225_000.0, 210_000.0)));
    }

    #[test]
    fn the_badge_starts_a_computation_at_most_every_few_minutes() {
        let throttle = BackgroundThrottle::default();
        let start = Instant::now();
        assert!(throttle.may_start(start));
        assert!(!throttle.may_start(start + StdDuration::from_secs(60)));
        assert!(!throttle.may_start(start + BACKGROUND_EVERY - StdDuration::from_secs(1)));
        assert!(throttle.may_start(start + BACKGROUND_EVERY));
    }
}
