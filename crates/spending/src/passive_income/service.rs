use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::{Duration as StdDuration, Instant};

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use futures::stream::{self, StreamExt};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use wealthfolio_core::accounts::{Account, AccountRepositoryTrait};
use wealthfolio_core::activities::{Activity, ActivityRepositoryTrait, ActivityStatus};
use wealthfolio_core::assets::{Asset, AssetKind, AssetRepositoryTrait, InstrumentType, QuoteMode};
use wealthfolio_core::fx::currency::normalize_amount;
use wealthfolio_core::fx::FxServiceTrait;
use wealthfolio_core::portfolio::snapshot::{
    is_quantity_significant, AccountStateSnapshot, SnapshotServiceTrait,
};
use wealthfolio_core::quotes::{
    DividendCalendar, DividendEvent, FetchDividendsParams, QuoteServiceTrait,
};
use wealthfolio_core::utils::time_utils::{
    activity_date_in_user_timezone, parse_user_timezone_or_default, user_today,
};

use super::dividends::{self, Announcement, ComingDividend, PerShare};
use super::forecast::{assemble, cadence_days, drop_replaced_estimates, horizon_end};
use super::interest::{InterestSchedule, ReceivedInterest, TreasuryRhythms};
use super::model::{
    PassiveIncomeForecast, PassiveIncomePayment, PassiveIncomeSource, PaymentStatus,
};
use crate::activity_classification::{decimal_to_f64, net_amount};
use crate::cash_activities::service::refund_links::bank_label;
use crate::treasury::service::recurrence_history_start;
use crate::treasury::TreasuryService;
use crate::CalculationQuality;

/// How long a holding's dividends, read from the market data providers, are kept.
const LOOKUP_TTL: StdDuration = StdDuration::from_secs(6 * 60 * 60);
/// A failed lookup is retried sooner.
const FAILED_LOOKUP_TTL: StdDuration = StdDuration::from_secs(15 * 60);
/// The dividend history read for a holding: two years and a little, so a yearly payer
/// shows twice.
const DIVIDEND_HISTORY_DAYS: i64 = 800;
/// How long one holding's lookup may take: past it, its dividends are missing, the rest of
/// the forecast is not held up.
const LOOKUP_TIMEOUT: StdDuration = StdDuration::from_secs(10);
/// How many holdings are looked up at the same time.
const LOOKUPS_AT_ONCE: usize = 4;
const TIMED_OUT: &str = "the lookup took too long";
/// A holding traded within these days may have been sold after an ex-date whose payment is
/// still to come (four months at most from the ex-date to the payment).
const DIVIDEND_STILL_OWED_DAYS: i64 = 130;

/// A holding's dividends per share and the next one announced, as the providers know them.
#[derive(Debug, Clone)]
struct ProviderDividends {
    events: Vec<DividendEvent>,
    calendar: DividendCalendar,
}

/// The passive income expected over the next twelve months, month by month: the interest
/// the Treasury tab's recurring operations lead to, and the dividends of the holdings held
/// today, from their past ones.
pub struct PassiveIncomeService {
    activity_repo: Arc<dyn ActivityRepositoryTrait>,
    account_repo: Arc<dyn AccountRepositoryTrait>,
    asset_repo: Arc<dyn AssetRepositoryTrait>,
    /// Positions carried across the splits recorded since their snapshot.
    snapshots: Arc<dyn SnapshotServiceTrait>,
    quote_service: Arc<dyn QuoteServiceTrait>,
    fx_service: Arc<dyn FxServiceTrait>,
    treasury: Arc<TreasuryService>,
    lookups: Mutex<HashMap<String, (Instant, Option<ProviderDividends>)>>,
}

impl PassiveIncomeService {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        activity_repo: Arc<dyn ActivityRepositoryTrait>,
        account_repo: Arc<dyn AccountRepositoryTrait>,
        asset_repo: Arc<dyn AssetRepositoryTrait>,
        snapshots: Arc<dyn SnapshotServiceTrait>,
        quote_service: Arc<dyn QuoteServiceTrait>,
        fx_service: Arc<dyn FxServiceTrait>,
        treasury: Arc<TreasuryService>,
    ) -> Self {
        Self {
            activity_repo,
            account_repo,
            asset_repo,
            snapshots,
            quote_service,
            fx_service,
            treasury,
            lookups: Mutex::new(HashMap::new()),
        }
    }

    /// The forecast for `account_ids` (the caller resolves the scope, as for the income
    /// summary). `timezone` decides today and each activity's day; every amount is
    /// converted to `base_currency` at today's rate.
    pub async fn forecast(
        &self,
        account_ids: &[String],
        timezone: &str,
        base_currency: &str,
    ) -> Result<PassiveIncomeForecast> {
        let today = user_today(parse_user_timezone_or_default(timezone));
        let until = horizon_end(today);
        if account_ids.is_empty() {
            return Ok(assemble(vec![], today, base_currency));
        }
        let accounts = self
            .account_repo
            .list(None, None, Some(account_ids))
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        let account_by_id: HashMap<&str, &Account> =
            accounts.iter().map(|a| (a.id.as_str(), a)).collect();
        let account_types: HashMap<String, String> = accounts
            .iter()
            .map(|a| (a.id.clone(), a.account_type.clone()))
            .collect();
        let account_name = |id: &str| {
            account_by_id
                .get(id)
                .map(|a| a.name.clone())
                .unwrap_or_else(|| id.to_string())
        };
        let activities = self
            .activity_repo
            .get_activities_by_account_ids(account_ids)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        let dated: Vec<(&Activity, NaiveDate)> = activities
            .iter()
            .map(|a| (a, activity_date_in_user_timezone(a.activity_date, timezone)))
            .collect();
        let fx = self.fx_service.as_ref();
        let mut quality = CalculationQuality::default();
        let mut to_base = |amount: f64, currency: &str| -> Option<f64> {
            let decimal = Decimal::from_f64_retain(amount)?;
            let (major, code) = normalize_amount(decimal, currency);
            match crate::fx::convert(fx, major, code, base_currency, today) {
                Some(converted) => converted.to_f64(),
                None => {
                    quality.record_missing(code);
                    None
                }
            }
        };

        // Interest: the rhythms of the interest received (see `interest`), and the payments
        // already recorded with a date to come.
        let since = recurrence_history_start(today);
        let mut received = Vec::new();
        let mut recorded = Vec::new();
        for (activity, day) in &dated {
            if activity.effective_type() != "INTEREST" {
                continue;
            }
            if *day > today {
                if *day <= until && is_coming(activity) {
                    let native = decimal_to_f64(activity.amount.unwrap_or_default().abs());
                    if let Some(amount) = to_base(native, &activity.currency) {
                        recorded.push(ReceivedInterest {
                            activity,
                            day: *day,
                            amount,
                        });
                    }
                }
                continue;
            }
            if *day < since || !activity.is_posted() {
                continue;
            }
            let net = decimal_to_f64(net_amount(activity, &account_types));
            if net <= 0.0 {
                continue;
            }
            if let Some(amount) = to_base(net, &activity.currency) {
                received.push(ReceivedInterest {
                    activity,
                    day: *day,
                    amount,
                });
            }
        }
        let interest_history_count = received.len() as u32;
        let schedule = TreasuryRhythms {
            dismissed: self.treasury.settings().await?.dismissed_recurrences,
        };
        let interest = schedule.coming(
            &received,
            &recorded,
            today,
            until,
            base_currency,
            &account_name,
        );
        let mut payments: Vec<PassiveIncomePayment> = interest.estimates;
        for (payment, rhythm) in recorded.iter().zip(interest.recorded_rhythms) {
            let native = decimal_to_f64(payment.activity.amount.unwrap_or_default().abs());
            payments.push(PassiveIncomePayment {
                recurrence_id: rhythm,
                ..recorded_payment(
                    payment.activity,
                    payment.day,
                    PassiveIncomeSource::Interest,
                    payment.amount,
                    native,
                    account_name(&payment.activity.account_id),
                    None,
                )
            });
        }

        // Dividends: the holdings held today, and those sold since a dividend they are
        // still owed (its ex-date passed, or the payment already recorded).
        let snapshots = self
            .snapshots
            .get_latest_snapshots_as_of(account_ids, today)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        let positions = dividend_holdings(held_positions(&snapshots), &dated, today);
        let asset_ids: Vec<String> = {
            let mut ids: Vec<String> = positions.keys().map(|(_, asset)| asset.clone()).collect();
            ids.sort();
            ids.dedup();
            ids
        };
        let assets: HashMap<String, Asset> = self
            .asset_repo
            .list_by_asset_ids(&asset_ids)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?
            .into_iter()
            .filter(|asset| {
                asset.kind == AssetKind::Investment
                    && matches!(asset.instrument_type, Some(InstrumentType::Equity) | None)
            })
            .map(|asset| (asset.id.clone(), asset))
            .collect();
        // The user's dividends: what was paid, per holding and account.
        let mut paid: HashMap<(&str, &str), Vec<(&Activity, NaiveDate)>> = HashMap::new();
        for (activity, day) in &dated {
            if activity.effective_type() != "DIVIDEND" {
                continue;
            }
            if let Some(asset_id) = activity.asset_id.as_deref() {
                paid.entry((activity.account_id.as_str(), asset_id))
                    .or_default()
                    .push((activity, *day));
            }
        }
        let looked_up: Vec<&Asset> = assets
            .values()
            .filter(|asset| asks_providers(asset))
            .collect();
        let provider: HashMap<String, Result<ProviderDividends, String>> =
            lookups_at_once(looked_up, LOOKUP_TIMEOUT, |asset| {
                self.provider_dividends(asset, today)
            })
            .await
            .into_iter()
            .map(|(asset, found)| {
                if found.as_ref().err().map(String::as_str) == Some(TIMED_OUT) {
                    self.remember(&asset.id, None);
                }
                (asset.id.clone(), found)
            })
            .collect();

        let mut holdings_checked = 0;
        let mut failed = Vec::new();
        for ((account_id, asset_id), quantity) in &positions {
            let Some(asset) = assets.get(asset_id) else {
                continue;
            };
            let is_held = *quantity > 0.0;
            if is_held {
                holdings_checked += 1;
            }
            let own: Vec<(&Activity, NaiveDate)> = paid
                .get(&(account_id.as_str(), asset_id.as_str()))
                .cloned()
                .unwrap_or_default();
            let past: Vec<&(&Activity, NaiveDate)> = own
                .iter()
                .filter(|(a, day)| *day <= today && a.is_posted())
                .collect();
            let symbol = asset
                .instrument_symbol
                .clone()
                .or_else(|| asset.display_code.clone());
            let label = asset
                .name
                .clone()
                .or_else(|| symbol.clone())
                .unwrap_or_else(|| asset_id.clone());
            let holding = Holding {
                account_id,
                account_name: account_name(account_id),
                asset_id,
                symbol: symbol.clone(),
                label,
                quantity: *quantity,
            };

            // Recorded with a date to come: confirmed, at its amount before withholding.
            for (activity, day) in &own {
                if *day > today && *day <= until && is_coming(activity) {
                    let native = recorded_gross(activity);
                    if let Some(amount) = to_base(native, &activity.currency) {
                        payments.push(recorded_payment(
                            activity,
                            *day,
                            PassiveIncomeSource::Dividend,
                            amount,
                            native,
                            holding.account_name.clone(),
                            Some(&holding),
                        ));
                    }
                }
            }

            let from_provider = match provider.get(asset_id) {
                Some(Ok(found)) if !found.events.is_empty() => Some(found),
                _ => None,
            };
            let coming = if let Some(found) = from_provider {
                let history: Vec<PerShare> = found
                    .events
                    .iter()
                    .filter_map(|event| {
                        Some(PerShare {
                            day: DateTime::<Utc>::from_timestamp(event.date, 0)?.date_naive(),
                            amount: event.amount,
                        })
                    })
                    .collect();
                let ex_dates: Vec<NaiveDate> = history.iter().map(|d| d.day).collect();
                let paid_days: Vec<NaiveDate> = past.iter().map(|(_, day)| *day).collect();
                let day_of = |seconds: Option<i64>| {
                    seconds
                        .and_then(|s| DateTime::<Utc>::from_timestamp(s, 0))
                        .map(|t| t.date_naive())
                };
                let announcement = Announcement {
                    ex_date: day_of(found.calendar.ex_date),
                    payment_date: day_of(found.calendar.payment_date),
                };
                Some((
                    dividends::project(
                        &history,
                        announcement,
                        dividends::observed_delay(&ex_dates, &paid_days),
                        today,
                        until,
                    ),
                    asset.quote_ccy.clone(),
                ))
            } else if !past.is_empty() {
                // No provider data: the user's own dividends, per share of what was held.
                let history = per_share_from_payments(
                    &past
                        .iter()
                        .map(|(a, day)| RecordedDividend {
                            day: *day,
                            amount: recorded_gross(a),
                            quantity: a.quantity.map(decimal_to_f64),
                            unit_price: a.unit_price.map(decimal_to_f64),
                            in_cash: is_cash_dividend(a),
                        })
                        .collect::<Vec<_>>(),
                    |day| self.quantity_on(account_id, asset_id, day),
                );
                let currency = past
                    .last()
                    .map(|(a, _)| a.currency.clone())
                    .unwrap_or_else(|| asset.quote_ccy.clone());
                Some((
                    dividends::project(&history, Announcement::default(), Some(0), today, until),
                    currency,
                ))
            } else {
                if let Some(Err(error)) = provider.get(asset_id) {
                    log::debug!("No dividend data for {asset_id}: {error}");
                    if is_held {
                        failed.push(symbol.unwrap_or_else(|| asset_id.clone()));
                    }
                }
                None
            };
            let Some((projection, currency)) = coming else {
                continue;
            };
            let recorded_days: Vec<NaiveDate> = own
                .iter()
                .filter(|(activity, _)| is_coming(activity))
                .map(|(_, day)| *day)
                .collect();
            let margin = (cadence_days(projection.cadence) / 4).min(20);
            for dividend in projection.coming {
                if already_recorded(&dividend, &recorded_days, margin) {
                    continue;
                }
                let Some(quantity) =
                    entitled_quantity(dividend.ex_date, today, holding.quantity, |day| {
                        self.quantity_on(account_id, asset_id, day)
                    })
                else {
                    continue;
                };
                let native = dividend.per_share * quantity;
                let Some(amount) = to_base(native, &currency) else {
                    continue;
                };
                payments.push(PassiveIncomePayment {
                    date: dividend.date.to_string(),
                    date_is_payment: dividend.date_is_payment,
                    source: PassiveIncomeSource::Dividend,
                    status: if dividend.confirmed {
                        PaymentStatus::Confirmed
                    } else {
                        PaymentStatus::Estimated
                    },
                    amount_is_known: dividend.amount_is_known,
                    cadence: projection.cadence,
                    account_id: holding.account_id.to_string(),
                    account_name: holding.account_name.clone(),
                    asset_id: Some(holding.asset_id.to_string()),
                    symbol: holding.symbol.clone(),
                    label: holding.label.clone(),
                    amount,
                    native_amount: native,
                    native_currency: currency.clone(),
                    ex_date: Some(dividend.ex_date.to_string()),
                    amount_per_share: Some(dividend.per_share),
                    quantity: Some(quantity),
                    past_min: None,
                    past_max: None,
                    past_payments: projection.past_payments,
                    amount_from_last: false,
                    recurrence_id: None,
                });
            }
        }

        drop_replaced_estimates(&mut payments);
        let mut forecast = assemble(payments, today, base_currency);
        failed.sort();
        failed.dedup();
        forecast.interest_history_count = interest_history_count;
        forecast.holdings_checked = holdings_checked;
        forecast.dividend_lookups_failed = failed;
        forecast.calculation_quality = quality;
        Ok(forecast)
    }

    /// The quantity of `asset_id` the account held at the end of `day`.
    fn quantity_on(&self, account_id: &str, asset_id: &str, day: NaiveDate) -> Option<f64> {
        let snapshot = self
            .snapshots
            .get_latest_snapshots_as_of(&[account_id.to_string()], day)
            .ok()?
            .remove(account_id)?;
        snapshot
            .positions
            .get(asset_id)
            .map(|position| decimal_to_f64(position.quantity))
            .filter(|quantity| *quantity > 0.0)
    }

    /// The holding's dividends per share and the next one announced, from the market data
    /// providers, kept a few hours.
    async fn provider_dividends(
        &self,
        asset: &Asset,
        today: NaiveDate,
    ) -> Result<ProviderDividends, String> {
        if let Some((at, cached)) = self
            .lookups
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&asset.id)
        {
            let ttl = if cached.is_some() {
                LOOKUP_TTL
            } else {
                FAILED_LOOKUP_TTL
            };
            if at.elapsed() < ttl {
                return cached
                    .clone()
                    .ok_or_else(|| "lookup failed recently".to_string());
            }
        }
        let params = |start: Option<NaiveDate>| FetchDividendsParams {
            symbol: asset
                .instrument_symbol
                .clone()
                .or_else(|| asset.display_code.clone())
                .unwrap_or_else(|| asset.id.clone()),
            exchange_mic: asset.instrument_exchange_mic.clone(),
            instrument_type: asset.instrument_type.clone(),
            quote_ccy: Some(asset.quote_ccy.clone()),
            preferred_provider: None,
            start,
            end: Some(today),
        };
        let found = match self
            .quote_service
            .fetch_dividends(params(Some(today - Duration::days(DIVIDEND_HISTORY_DAYS))))
            .await
        {
            Ok(events) => {
                // A holding that pays has its next dividend announced in time; one that
                // never paid needs no second request.
                let calendar = if events.is_empty() {
                    DividendCalendar::default()
                } else {
                    self.quote_service
                        .fetch_dividend_calendar(params(None))
                        .await
                        .unwrap_or_default()
                };
                Ok(ProviderDividends { events, calendar })
            }
            Err(error) => Err(error.to_string()),
        };
        self.remember(&asset.id, found.clone().ok());
        found
    }

    /// Keeps a holding's lookup, `None` when it failed.
    fn remember(&self, asset_id: &str, found: Option<ProviderDividends>) {
        self.lookups
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(asset_id.to_string(), (Instant::now(), found));
    }
}

/// `lookup` of each key, `LOOKUPS_AT_ONCE` at a time, each given `limit` at most: one that
/// hangs fails alone, as `TIMED_OUT`.
async fn lookups_at_once<K, V, F, Fut>(
    keys: Vec<K>,
    limit: StdDuration,
    lookup: F,
) -> Vec<(K, Result<V, String>)>
where
    K: Copy,
    F: Fn(K) -> Fut,
    Fut: Future<Output = Result<V, String>>,
{
    stream::iter(keys)
        .map(|key| {
            let found = tokio::time::timeout(limit, lookup(key));
            async move {
                let found = found.await.unwrap_or_else(|_| Err(TIMED_OUT.to_string()));
                (key, found)
            }
        })
        .buffer_unordered(LOOKUPS_AT_ONCE)
        .collect()
        .await
}

/// The quantity of each holding (account, asset) the accounts hold today: one sold to
/// zero is gone, and so are its dividends.
fn held_positions(
    snapshots: &HashMap<String, AccountStateSnapshot>,
) -> BTreeMap<(String, String), f64> {
    let mut positions = BTreeMap::new();
    for (account_id, snapshot) in snapshots {
        for (asset_id, position) in &snapshot.positions {
            if is_quantity_significant(&position.quantity) && position.quantity > Decimal::ZERO {
                positions.insert(
                    (account_id.clone(), asset_id.clone()),
                    decimal_to_f64(position.quantity),
                );
            }
        }
    }
    positions
}

/// The holdings a dividend may come from, with the quantity held today: those held, and
/// those sold to zero since a dividend they are still owed, its ex-date passed or its
/// payment recorded with a date to come. A sale within the last `DIVIDEND_STILL_OWED_DAYS`
/// may have followed an ex-date whose payment is still on its way.
fn dividend_holdings(
    held: BTreeMap<(String, String), f64>,
    dated: &[(&Activity, NaiveDate)],
    today: NaiveDate,
) -> BTreeMap<(String, String), f64> {
    let recently = today - Duration::days(DIVIDEND_STILL_OWED_DAYS);
    let mut holdings = BTreeMap::new();
    for (activity, day) in dated {
        let Some(asset_id) = activity.asset_id.as_deref() else {
            continue;
        };
        let may_be_owed = if *day > today {
            activity.effective_type() == "DIVIDEND"
        } else {
            *day > recently
        };
        if may_be_owed {
            holdings.insert((activity.account_id.clone(), asset_id.to_string()), 0.0);
        }
    }
    holdings.extend(held);
    holdings
}

/// Whether the providers are asked for a holding's dividends: a listed security priced
/// from the market, with a symbol to look up.
fn asks_providers(asset: &Asset) -> bool {
    asset.quote_mode == QuoteMode::Market
        && asset.instrument_type == Some(InstrumentType::Equity)
        && (asset.instrument_symbol.is_some() || asset.display_code.is_some())
}

/// A dated activity still to come: posted or pending, not a draft nor cancelled.
fn is_coming(activity: &Activity) -> bool {
    matches!(
        activity.status,
        ActivityStatus::Posted | ActivityStatus::Pending
    )
}

/// The holding a dividend is paid on.
struct Holding<'a> {
    account_id: &'a str,
    account_name: String,
    asset_id: &'a str,
    symbol: Option<String>,
    label: String,
    quantity: f64,
}

/// A payment the user recorded with a date to come: confirmed, at its own amount.
fn recorded_payment(
    activity: &Activity,
    day: NaiveDate,
    source: PassiveIncomeSource,
    amount: f64,
    native: f64,
    account_name: String,
    holding: Option<&Holding>,
) -> PassiveIncomePayment {
    PassiveIncomePayment {
        date: day.to_string(),
        date_is_payment: true,
        source,
        status: PaymentStatus::Confirmed,
        amount_is_known: true,
        cadence: None,
        account_id: activity.account_id.clone(),
        account_name,
        asset_id: holding.map(|h| h.asset_id.to_string()),
        symbol: holding.and_then(|h| h.symbol.clone()),
        // Interest is named by the bank's wording, or by the screens: never by its type.
        label: holding.map(|h| h.label.clone()).unwrap_or_else(|| {
            bank_label(activity)
                .map(str::trim)
                .unwrap_or_default()
                .to_string()
        }),
        amount,
        native_amount: native,
        native_currency: activity.currency.clone(),
        ex_date: None,
        amount_per_share: None,
        quantity: holding
            .map(|h| h.quantity)
            .filter(|quantity| *quantity > 0.0),
        past_min: None,
        past_max: None,
        past_payments: 0,
        amount_from_last: false,
        recurrence_id: None,
    }
}

/// The shares a dividend is paid on: those held the evening before its ex-date when that
/// has passed (a holding bought since gets nothing, one partly or wholly sold since is
/// still paid on what it held), today's for one still to come.
fn entitled_quantity(
    ex_date: NaiveDate,
    today: NaiveDate,
    held_today: f64,
    quantity_on: impl Fn(NaiveDate) -> Option<f64>,
) -> Option<f64> {
    if ex_date > today {
        return Some(held_today).filter(|held| *held > 0.0);
    }
    quantity_on(ex_date - Duration::days(1)).filter(|held| *held > 0.0)
}

/// Whether the user already recorded the payment of `dividend`, paid or to come: a dividend
/// of the holding from its ex-date to a little after its expected payment (`margin` days),
/// or, when only the ex-date is known, to the latest such a payment usually comes.
fn already_recorded(dividend: &ComingDividend, recorded: &[NaiveDate], margin: i64) -> bool {
    let end = if dividend.date_is_payment {
        dividend.date + Duration::days(margin)
    } else {
        dividend.ex_date + Duration::days(60)
    };
    recorded
        .iter()
        .any(|day| *day >= dividend.ex_date && *day <= end)
}

/// Whether a recorded dividend was paid in cash: a reinvested one (DRIP) or one paid in
/// shares keeps the shares' price as its unit price, not the dividend per share.
fn is_cash_dividend(activity: &Activity) -> bool {
    activity
        .subtype
        .as_deref()
        .is_none_or(|subtype| subtype.trim().is_empty())
}

/// What a recorded dividend paid before withholding, as the market data gives it: its
/// amount (for one reinvested, the shares' value) and the tax withheld, when recorded.
fn recorded_gross(activity: &Activity) -> f64 {
    let amount = activity
        .amount
        .map(|amount| amount.abs())
        .filter(|amount| !amount.is_zero())
        .or_else(|| {
            activity
                .quantity?
                .abs()
                .checked_mul(activity.unit_price?.abs())
        })
        .unwrap_or_default();
    let tax = activity.tax.unwrap_or_default().abs();
    decimal_to_f64(amount.checked_add(tax).unwrap_or(amount))
}

/// A dividend the user recorded: its total before withholding and, when the import kept
/// them, the shares and the amount per share.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RecordedDividend {
    pub day: NaiveDate,
    pub amount: f64,
    pub quantity: Option<f64>,
    pub unit_price: Option<f64>,
    /// Paid in cash: only then is `unit_price` the dividend per share.
    pub in_cash: bool,
}

/// Each recorded dividend per share: a cash dividend's own amount per share when the import
/// kept it, else its total over the shares held the day before it was paid (`quantity_on`):
/// those the dividend was owed on, not the ones it bought when reinvested. One without
/// either is left out: a dividend paid on fewer shares than today's must not be counted on
/// today's. The ex-date is not known here; the day before the payment is the nearest.
pub(crate) fn per_share_from_payments(
    recorded: &[RecordedDividend],
    quantity_on: impl Fn(NaiveDate) -> Option<f64>,
) -> Vec<PerShare> {
    let mut history: Vec<PerShare> = recorded
        .iter()
        .filter_map(|dividend| {
            let own = dividend
                .unit_price
                .filter(|price| dividend.in_cash && *price > 0.0)
                .filter(|_| dividend.quantity.is_some_and(|q| q > 0.0));
            let amount = match own {
                Some(price) => price,
                None => {
                    let held = quantity_on(dividend.day - Duration::days(1));
                    dividend.amount / held.filter(|q| *q > 0.0)?
                }
            };
            (amount > 0.0).then_some(PerShare {
                day: dividend.day,
                amount,
            })
        })
        .collect();
    history.sort_by_key(|d| d.day);
    history
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn recorded(day: NaiveDate, amount: f64) -> RecordedDividend {
        RecordedDividend {
            day,
            amount,
            quantity: None,
            unit_price: None,
            in_cash: true,
        }
    }

    #[test]
    fn recorded_dividends_are_counted_per_share_of_what_was_held() {
        // 10 shares until the summer, 20 after: the same dividend per share.
        let payments = [
            recorded(date(2026, 3, 20), 5.0),
            recorded(date(2026, 6, 20), 5.0),
            recorded(date(2026, 9, 20), 10.0),
            recorded(date(2026, 12, 18), 10.0),
        ];
        let held = |day: NaiveDate| Some(if day < date(2026, 7, 1) { 10.0 } else { 20.0 });
        let history = per_share_from_payments(&payments, held);
        assert!(history.iter().all(|d| d.amount == 0.5));
        // Projected on today's 20 shares: 10 a quarter, not 7.5.
        let projection = dividends::project(
            &history,
            Announcement::default(),
            Some(0),
            date(2026, 12, 19),
            date(2027, 11, 30),
        );
        assert_eq!(projection.coming.len(), 3);
        assert!(projection
            .coming
            .iter()
            .all(|c| c.per_share * 20.0 == 10.0 && !c.confirmed));
        assert_eq!(projection.coming[0].date, date(2027, 3, 18));
    }

    #[test]
    fn an_amount_per_share_kept_by_the_import_wins_and_unknown_holdings_are_left_out() {
        let payments = [
            RecordedDividend {
                day: date(2026, 4, 1),
                amount: 30.0,
                quantity: Some(10.0),
                unit_price: Some(3.0),
                in_cash: true,
            },
            recorded(date(2026, 10, 1), 30.0),
        ];
        let history = per_share_from_payments(&payments, |_| None);
        assert_eq!(
            history,
            vec![PerShare {
                day: date(2026, 4, 1),
                amount: 3.0
            }]
        );
    }

    #[test]
    fn a_dividend_whose_ex_date_passed_is_paid_on_the_shares_held_the_day_before() {
        let today = date(2026, 12, 19);
        let bought = date(2026, 12, 10);
        let held = |day: NaiveDate| (day >= bought).then_some(30.0);
        // Bought after the ex-date: nothing.
        assert_eq!(
            entitled_quantity(date(2026, 12, 2), today, 30.0, held),
            None
        );
        // Held before it: paid on what was held then.
        let before = |_: NaiveDate| Some(10.0);
        assert_eq!(
            entitled_quantity(date(2026, 12, 2), today, 30.0, before),
            Some(10.0)
        );
        // Still to come: today's shares.
        assert_eq!(
            entitled_quantity(date(2027, 3, 2), today, 30.0, held),
            Some(30.0)
        );
        // Sold to zero since the ex-date: still owed what was held then, nothing after.
        assert_eq!(
            entitled_quantity(date(2026, 12, 2), today, 0.0, before),
            Some(10.0)
        );
        assert_eq!(
            entitled_quantity(date(2027, 3, 2), today, 0.0, before),
            None
        );
    }

    #[test]
    fn a_reinvested_dividend_is_counted_per_share_owed_not_at_the_share_price() {
        // 200 shares; the dividend, 100, bought 2 more at 50 on the day it was paid.
        let paid = date(2026, 9, 20);
        let drip = RecordedDividend {
            day: paid,
            amount: 100.0,
            quantity: Some(2.0),
            unit_price: Some(50.0),
            in_cash: false,
        };
        let held = |day: NaiveDate| Some(if day < paid { 200.0 } else { 202.0 });
        assert_eq!(
            per_share_from_payments(&[drip], held),
            vec![PerShare {
                day: paid,
                amount: 0.5
            }]
        );
    }

    fn dividend_activity(subtype: Option<&str>) -> Activity {
        Activity {
            id: "d".to_string(),
            account_id: "broker".to_string(),
            asset_id: Some("asset".to_string()),
            activity_type: "DIVIDEND".to_string(),
            activity_type_override: None,
            source_type: None,
            subtype: subtype.map(str::to_string),
            status: ActivityStatus::Posted,
            activity_date: Utc::now(),
            settlement_date: None,
            quantity: None,
            unit_price: None,
            amount: None,
            fee: None,
            tax: None,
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
    fn a_recorded_dividend_counts_before_withholding() {
        let net = Activity {
            amount: Some(Decimal::from(85)),
            tax: Some(Decimal::from(-15)),
            ..dividend_activity(None)
        };
        assert_eq!(recorded_gross(&net), 100.0);
        assert!(is_cash_dividend(&net));
        let reinvested = Activity {
            quantity: Some(Decimal::from(2)),
            unit_price: Some(Decimal::from(50)),
            ..dividend_activity(Some("DRIP"))
        };
        assert_eq!(recorded_gross(&reinvested), 100.0);
        assert!(!is_cash_dividend(&reinvested));
    }

    #[test]
    fn a_dividend_the_user_already_recorded_is_not_counted_again() {
        let dividend = ComingDividend {
            ex_date: date(2026, 12, 2),
            date: date(2026, 12, 24),
            date_is_payment: true,
            per_share: 1.0,
            confirmed: true,
            amount_is_known: true,
        };
        // Paid earlier than expected, or recorded for a little later.
        assert!(already_recorded(&dividend, &[date(2026, 12, 15)], 20));
        assert!(already_recorded(&dividend, &[date(2027, 1, 10)], 20));
        // The previous one, before the ex-date, or the next one: not this one.
        assert!(!already_recorded(&dividend, &[date(2026, 11, 30)], 20));
        assert!(!already_recorded(&dividend, &[date(2027, 1, 20)], 20));
        // Only the ex-date known: a payment within two months of it.
        let unknown_payment = ComingDividend {
            date: dividend.ex_date,
            date_is_payment: false,
            ..dividend
        };
        assert!(already_recorded(&unknown_payment, &[date(2027, 1, 20)], 20));
    }

    #[tokio::test]
    async fn a_lookup_that_hangs_fails_alone_and_four_run_at_once() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let running = AtomicUsize::new(0);
        let most = AtomicUsize::new(0);
        let keys: Vec<usize> = (0..9).collect();
        let started = Instant::now();
        let found = lookups_at_once(keys, StdDuration::from_millis(300), |key| {
            let (running, most) = (&running, &most);
            async move {
                let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                most.fetch_max(now, Ordering::SeqCst);
                if key == 4 {
                    std::future::pending::<()>().await;
                }
                tokio::time::sleep(StdDuration::from_millis(20)).await;
                running.fetch_sub(1, Ordering::SeqCst);
                Ok::<usize, String>(key * 10)
            }
        })
        .await;
        assert!(started.elapsed() < StdDuration::from_secs(5));
        assert_eq!(found.len(), 9);
        for (key, result) in found {
            if key == 4 {
                assert_eq!(result, Err(TIMED_OUT.to_string()));
            } else {
                assert_eq!(result, Ok(key * 10));
            }
        }
        assert_eq!(most.load(Ordering::SeqCst), LOOKUPS_AT_ONCE);
    }

    #[test]
    fn a_holding_sold_to_zero_is_not_held() {
        use wealthfolio_core::portfolio::snapshot::Position;
        let position = |asset: &str, quantity: i64| {
            (
                asset.to_string(),
                Position {
                    asset_id: asset.to_string(),
                    quantity: Decimal::from(quantity),
                    ..Default::default()
                },
            )
        };
        let snapshot = AccountStateSnapshot {
            account_id: "broker".into(),
            positions: [position("kept", 12), position("sold", 0)]
                .into_iter()
                .collect(),
            ..Default::default()
        };
        let snapshots = [("broker".to_string(), snapshot)].into_iter().collect();
        let held = held_positions(&snapshots);
        assert_eq!(held.len(), 1);
        assert_eq!(
            held.get(&("broker".to_string(), "kept".to_string())),
            Some(&12.0)
        );
    }

    #[test]
    fn a_holding_sold_since_a_dividend_it_is_owed_is_still_looked_at() {
        let today = date(2026, 12, 19);
        let on = |asset: &str, kind: &str| Activity {
            asset_id: Some(asset.to_string()),
            activity_type: kind.to_string(),
            ..dividend_activity(None)
        };
        let (kept, sold, recorded, old) = (
            on("kept", "BUY"),
            on("sold", "SELL"),
            on("recorded", "DIVIDEND"),
            on("old", "SELL"),
        );
        let dated = [
            (&kept, date(2025, 3, 1)),
            (&sold, date(2026, 12, 10)),
            (&recorded, date(2027, 1, 8)),
            (&old, date(2026, 3, 1)),
        ];
        let held = [(("broker".to_string(), "kept".to_string()), 12.0)]
            .into_iter()
            .collect();
        let holdings = dividend_holdings(held, &dated, today);
        let found: Vec<(&str, f64)> = holdings
            .iter()
            .map(|((_, asset), quantity)| (asset.as_str(), *quantity))
            .collect();
        assert_eq!(
            found,
            vec![("kept", 12.0), ("recorded", 0.0), ("sold", 0.0)]
        );
    }

    #[test]
    fn only_a_listed_security_priced_from_the_market_is_looked_up() {
        let listed = Asset {
            id: "a".into(),
            kind: AssetKind::Investment,
            quote_mode: QuoteMode::Market,
            instrument_type: Some(InstrumentType::Equity),
            instrument_symbol: Some("ABC".into()),
            ..Default::default()
        };
        assert!(asks_providers(&listed));
        assert!(!asks_providers(&Asset {
            quote_mode: QuoteMode::Manual,
            ..listed.clone()
        }));
        assert!(!asks_providers(&Asset {
            instrument_type: Some(InstrumentType::Crypto),
            ..listed.clone()
        }));
    }
}
