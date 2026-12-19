//! The funds' ongoing charges read from the market data provider. Profile
//! enrichment reads them when an asset is created; the funds held before
//! that, or whose figure the provider lacked, are read here, on demand, and
//! the figure is kept on the asset (`metadata.profile.expenseRatio`), where
//! enrichment puts it. Nothing else of the asset is touched, and nothing is
//! recalculated: the write goes to the asset store, without a domain event
//! (the ratio plays no part in any valuation).

use std::collections::HashSet;
use std::future::Future;
use std::time::{Duration, Instant};

use chrono::NaiveDate;
use log::warn;
use serde::Serialize;
use serde_json::{Map, Value};

use super::envelopes_fiscal_service::{may_be_fund, provider_ongoing_charges_pct};
use super::envelopes_overview::can_hold_envelope;
use super::envelopes_service::EnvelopeService;
use super::envelopes_traits::EnvelopeServiceTrait;
use crate::assets::{Asset, ExpenseRatioRead, QuoteMode};
use crate::errors::Result;
use crate::portfolio::holdings::HoldingType;

/// A fund the provider had no figure for is asked again after this long.
pub const PROVIDER_RECHECK_DAYS: i64 = 30;
/// A fund whose read failed is asked again after this long.
pub const PROVIDER_RETRY_DAYS: i64 = 1;
const CHECKED_AT: &str = "expenseRatioCheckedAt";
const FAILED_AT: &str = "expenseRatioFailedAt";
const EXPENSE_RATIO: &str = "expenseRatio";

/// How long one read of the provider may take, and how it spaces requests.
#[derive(Debug, Clone, Copy)]
pub struct ProviderReadBudget {
    /// For the whole batch: what is left waits for the next read.
    pub total: Duration,
    /// For one fund.
    pub per_request: Duration,
    /// Between two requests, to stay under the provider's rate limit.
    pub pause: Duration,
    pub max_funds: usize,
}

impl Default for ProviderReadBudget {
    fn default() -> Self {
        Self {
            total: Duration::from_secs(30),
            per_request: Duration::from_secs(15),
            pause: Duration::from_millis(400),
            max_funds: 25,
        }
    }
}

/// What the provider said about one fund.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ProviderAnswer {
    /// Its expense ratio, as a fraction.
    Found(f64),
    /// It has none for this fund.
    NotFound,
    /// The request failed: asked again in a day.
    Failed,
}

impl ProviderAnswer {
    /// From a profile read: a ratio, « none », or a failure told apart.
    pub fn of(ratio: Option<f64>, read: ExpenseRatioRead) -> Self {
        match (ratio, read) {
            (_, ExpenseRatioRead::Failed) => ProviderAnswer::Failed,
            (Some(ratio), _) => ProviderAnswer::Found(ratio),
            (None, _) => ProviderAnswer::NotFound,
        }
    }
}

/// What a read of the provider's ongoing charges found.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderChargesRead {
    /// Funds whose ongoing charges the provider gave.
    pub read: usize,
    /// Funds the provider has no figure for (asked again in 30 days).
    pub not_found: usize,
    /// Funds whose read failed (network, rate limit): asked again in a day,
    /// after the others.
    pub failed: usize,
    /// Funds left for a next read, the time budget being spent.
    pub left: usize,
}

fn profile_date(asset: &Asset, key: &str) -> Option<NaiveDate> {
    let text = asset
        .metadata
        .as_ref()?
        .get("profile")?
        .get(key)?
        .as_str()?;
    NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()
}

/// Whether the provider should be asked for this asset's ongoing charges:
/// a fund priced by the market, whose charges are not known, that was not
/// answered « none » in the last 30 days nor failed in the last day.
pub fn needs_provider_charges(asset: &Asset, today: NaiveDate) -> bool {
    asset.quote_mode == QuoteMode::Market
        && may_be_fund(Some(asset), asset.instrument_type.as_ref())
        && provider_ongoing_charges_pct(asset).is_none()
        && profile_date(asset, CHECKED_AT)
            .is_none_or(|day| (today - day).num_days() >= PROVIDER_RECHECK_DAYS)
        && profile_date(asset, FAILED_AT)
            .is_none_or(|day| (today - day).num_days() >= PROVIDER_RETRY_DAYS)
}

/// The funds to ask, in turn: those that never failed first, then the
/// oldest failures, so a fund that keeps failing does not hold the others.
pub fn provider_queue(assets: Vec<Asset>, today: NaiveDate) -> Vec<Asset> {
    let mut queue: Vec<Asset> = assets
        .into_iter()
        .filter(|asset| needs_provider_charges(asset, today))
        .collect();
    queue.sort_by_key(|asset| profile_date(asset, FAILED_AT));
    queue
}

/// The asset's metadata with the provider's answer: the ratio (a fraction)
/// and the day it was answered, or the day it failed; every other key is
/// kept.
pub fn with_provider_charges(
    metadata: Option<&Value>,
    answer: ProviderAnswer,
    today: NaiveDate,
) -> Value {
    let mut root = metadata
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut profile = root
        .get("profile")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_else(Map::new);
    let day = Value::String(today.format("%Y-%m-%d").to_string());
    match answer {
        ProviderAnswer::Found(ratio) => {
            if let Some(ratio) = serde_json::Number::from_f64(ratio) {
                profile.insert(EXPENSE_RATIO.to_string(), Value::Number(ratio));
            }
            profile.insert(CHECKED_AT.to_string(), day);
            profile.remove(FAILED_AT);
        }
        ProviderAnswer::NotFound => {
            profile.insert(CHECKED_AT.to_string(), day);
            profile.remove(FAILED_AT);
        }
        ProviderAnswer::Failed => {
            profile.insert(FAILED_AT.to_string(), day);
        }
    }
    root.insert("profile".to_string(), Value::Object(profile));
    Value::Object(root)
}

/// Asks the provider for each fund of `queue` in turn, within `budget`, and
/// stores each answer. A store that fails counts the fund as failed.
pub async fn read_provider_queue<F, FFut, S, SFut>(
    queue: Vec<Asset>,
    budget: ProviderReadBudget,
    mut fetch: F,
    mut store: S,
) -> ProviderChargesRead
where
    F: FnMut(Asset) -> FFut,
    FFut: Future<Output = ProviderAnswer>,
    S: FnMut(String, ProviderAnswer) -> SFut,
    SFut: Future<Output = Result<()>>,
{
    let started = Instant::now();
    let mut outcome = ProviderChargesRead::default();
    let total = queue.len();
    for (n, asset) in queue.into_iter().enumerate() {
        if n > 0 && !budget.pause.is_zero() {
            tokio::time::sleep(budget.pause).await;
        }
        let spent = started.elapsed();
        if n >= budget.max_funds || spent >= budget.total {
            outcome.left = total - n;
            break;
        }
        let wait = budget.per_request.min(budget.total - spent);
        let id = asset.id.clone();
        let answer = tokio::time::timeout(wait, fetch(asset))
            .await
            .unwrap_or_else(|_| {
                warn!("Ongoing charges of {id}: the provider did not answer in time");
                ProviderAnswer::Failed
            });
        if let Err(error) = store(id.clone(), answer).await {
            warn!("Ongoing charges of {id}: not stored: {error}");
            outcome.failed += 1;
            continue;
        }
        match answer {
            ProviderAnswer::Found(_) => outcome.read += 1,
            ProviderAnswer::NotFound => outcome.not_found += 1,
            ProviderAnswer::Failed => outcome.failed += 1,
        }
    }
    outcome
}

impl EnvelopeService {
    /// The funds held in the active accounts, by asset id.
    async fn held_fund_ids(&self) -> Result<Vec<String>> {
        let sources = self.fiscal_sources()?;
        let base_currency = self.base_currency()?;
        let mut ids = Vec::new();
        let mut seen = HashSet::new();
        for account in self.account_service.get_all_accounts()? {
            if !account.is_active || !can_hold_envelope(&account) {
                continue;
            }
            let holdings = match sources
                .holdings
                .get_holdings(&account.id, &base_currency)
                .await
            {
                Ok(holdings) => holdings,
                Err(error) => {
                    warn!("Ongoing charges: no positions for an account: {error}");
                    continue;
                }
            };
            for holding in holdings {
                if holding.holding_type != HoldingType::Security {
                    continue;
                }
                if let Some(instrument) = holding.instrument {
                    if seen.insert(instrument.id.clone()) {
                        ids.push(instrument.id);
                    }
                }
            }
        }
        Ok(ids)
    }

    pub(super) async fn read_provider_charges(
        &self,
        asset_ids: Option<Vec<String>>,
    ) -> Result<ProviderChargesRead> {
        let sources = self.fiscal_sources()?.clone();
        let today = self.today();
        let ids = match asset_ids {
            Some(ids) => ids,
            None => self.held_fund_ids().await?,
        };
        let entered: HashSet<String> = sources
            .repository
            .list_ongoing_charges()?
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        let assets: Vec<Asset> = ids
            .iter()
            .filter(|id| !entered.contains(*id))
            .filter_map(|id| sources.asset_store.get_by_id(id).ok().map(Asset::enrich))
            .collect();
        let queue = provider_queue(assets, today);

        let quotes = sources.quotes.clone();
        let store = sources.asset_store.clone();
        Ok(read_provider_queue(
            queue,
            ProviderReadBudget::default(),
            |asset| {
                let quotes = quotes.clone();
                async move {
                    match quotes.get_asset_profile(&asset).await {
                        Ok(profile) => {
                            ProviderAnswer::of(profile.expense_ratio, profile.expense_ratio_read)
                        }
                        Err(error) => {
                            warn!(
                                "Ongoing charges of {}: the provider failed: {error}",
                                asset.id
                            );
                            ProviderAnswer::Failed
                        }
                    }
                }
            },
            |id, answer| {
                let store = store.clone();
                async move {
                    // Re-read: the asset may have been edited during the request.
                    let latest = store.get_by_id(&id)?;
                    let metadata = with_provider_charges(latest.metadata.as_ref(), answer, today);
                    store.update_metadata(&id, metadata).await.map(|_| ())
                }
            },
        )
        .await)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::{Arc, Mutex};

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn fund(metadata: Option<Value>) -> Asset {
        Asset {
            id: "fund".into(),
            quote_mode: QuoteMode::Market,
            metadata,
            ..Default::default()
        }
    }

    fn etf(id: &str, extra: Value) -> Asset {
        let mut profile = json!({"quoteType": "ETF"});
        profile
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        Asset {
            id: id.into(),
            ..fund(Some(json!({ "profile": profile })))
        }
    }

    #[test]
    fn keeps_every_other_key_and_adds_the_ratio_and_the_day() {
        let before = json!({"option": {"strike": 1}, "profile": {"quoteType": "ETF", "sectors": "[]", "expenseRatioFailedAt": "2026-12-18"}});
        let after = with_provider_charges(
            Some(&before),
            ProviderAnswer::Found(0.0022),
            day(2026, 12, 19),
        );
        assert_eq!(
            after,
            json!({
                "option": {"strike": 1},
                "profile": {
                    "quoteType": "ETF",
                    "sectors": "[]",
                    "expenseRatio": 0.0022,
                    "expenseRatioCheckedAt": "2026-12-19"
                }
            })
        );
        assert_eq!(
            provider_ongoing_charges_pct(&fund(Some(after))),
            Some(rust_decimal::Decimal::new(22, 2))
        );
    }

    #[test]
    fn without_a_ratio_only_the_day_is_kept() {
        let after = with_provider_charges(None, ProviderAnswer::NotFound, day(2026, 12, 19));
        assert_eq!(
            after,
            json!({"profile": {"expenseRatioCheckedAt": "2026-12-19"}})
        );
    }

    #[test]
    fn a_failure_is_not_stored_as_no_ratio_and_is_retried_the_next_day() {
        let today = day(2026, 12, 19);
        let after = with_provider_charges(None, ProviderAnswer::Failed, today);
        assert_eq!(
            after,
            json!({"profile": {"expenseRatioFailedAt": "2026-12-19"}})
        );
        let failed_today = etf("a", json!({"expenseRatioFailedAt": "2026-12-19"}));
        assert!(!needs_provider_charges(&failed_today, today));
        assert!(needs_provider_charges(&failed_today, day(2026, 12, 20)));
        // A profile whose ratio read failed is a failure, whatever its ratio.
        assert_eq!(
            ProviderAnswer::of(None, ExpenseRatioRead::Failed),
            ProviderAnswer::Failed
        );
        assert_eq!(
            ProviderAnswer::of(None, ExpenseRatioRead::NotFound),
            ProviderAnswer::NotFound
        );
        assert_eq!(
            ProviderAnswer::of(Some(0.002), ExpenseRatioRead::Found),
            ProviderAnswer::Found(0.002)
        );
    }

    #[test]
    fn funds_that_failed_wait_behind_the_others() {
        let today = day(2026, 12, 19);
        let queue = provider_queue(
            vec![
                etf("failed-17", json!({"expenseRatioFailedAt": "2026-12-17"})),
                etf("new", json!({})),
                etf("failed-15", json!({"expenseRatioFailedAt": "2026-12-15"})),
                etf("known", json!({"expenseRatio": 0.001})),
            ],
            today,
        );
        let ids: Vec<&str> = queue.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["new", "failed-15", "failed-17"]);
    }

    #[test]
    fn asks_again_after_thirty_days_only_for_unknown_market_funds() {
        let today = day(2026, 12, 19);
        assert!(needs_provider_charges(&etf("a", json!({})), today));
        assert!(!needs_provider_charges(
            &etf("a", json!({"expenseRatio": 0.002})),
            today
        ));
        assert!(!needs_provider_charges(
            &etf("a", json!({"expenseRatioCheckedAt": "2026-12-01"})),
            today
        ));
        assert!(needs_provider_charges(
            &etf("a", json!({"expenseRatioCheckedAt": "2026-11-19"})),
            today
        ));
        let stock = fund(Some(json!({"profile": {"quoteType": "EQUITY"}})));
        assert!(!needs_provider_charges(&stock, today));
        let manual = Asset {
            quote_mode: QuoteMode::Manual,
            ..etf("a", json!({}))
        };
        assert!(!needs_provider_charges(&manual, today));
    }

    fn budget(total_ms: u64) -> ProviderReadBudget {
        ProviderReadBudget {
            total: Duration::from_millis(total_ms),
            per_request: Duration::from_millis(total_ms),
            pause: Duration::ZERO,
            max_funds: 25,
        }
    }

    #[tokio::test]
    async fn stores_each_answer_and_counts_them() {
        let stored: Arc<Mutex<Vec<(String, ProviderAnswer)>>> = Arc::default();
        let queue = vec![
            etf("found", json!({})),
            etf("none", json!({})),
            etf("refused", json!({})),
        ];
        let sink = stored.clone();
        let outcome = read_provider_queue(
            queue,
            budget(5_000),
            |asset| async move {
                match asset.id.as_str() {
                    "found" => ProviderAnswer::Found(0.003),
                    "none" => ProviderAnswer::NotFound,
                    _ => ProviderAnswer::Failed,
                }
            },
            move |id, answer| {
                sink.lock().unwrap().push((id, answer));
                async { Ok(()) }
            },
        )
        .await;
        assert_eq!(
            outcome,
            ProviderChargesRead {
                read: 1,
                not_found: 1,
                failed: 1,
                left: 0
            }
        );
        assert_eq!(
            stored.lock().unwrap().clone(),
            vec![
                ("found".to_string(), ProviderAnswer::Found(0.003)),
                ("none".to_string(), ProviderAnswer::NotFound),
                ("refused".to_string(), ProviderAnswer::Failed),
            ]
        );
    }

    #[tokio::test]
    async fn stops_when_the_time_budget_is_spent_and_a_slow_answer_is_a_failure() {
        let queue: Vec<Asset> = (0..10).map(|n| etf(&format!("f{n}"), json!({}))).collect();
        let stored: Arc<Mutex<Vec<(String, ProviderAnswer)>>> = Arc::default();
        let sink = stored.clone();
        let outcome = read_provider_queue(
            queue,
            ProviderReadBudget {
                total: Duration::from_millis(300),
                per_request: Duration::from_millis(100),
                pause: Duration::ZERO,
                max_funds: 25,
            },
            |_| async {
                // Slower than one request may take.
                tokio::time::sleep(Duration::from_millis(1_000)).await;
                ProviderAnswer::Found(0.001)
            },
            move |id, answer| {
                sink.lock().unwrap().push((id, answer));
                async { Ok(()) }
            },
        )
        .await;
        assert!(outcome.left > 0, "{outcome:?}");
        assert_eq!(outcome.read, 0);
        assert_eq!(outcome.failed + outcome.left, 10);
        assert!(stored
            .lock()
            .unwrap()
            .iter()
            .all(|(_, answer)| *answer == ProviderAnswer::Failed));
    }
}
