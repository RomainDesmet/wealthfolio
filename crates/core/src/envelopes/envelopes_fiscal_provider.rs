//! The funds' ongoing charges read from the market data provider. Profile
//! enrichment reads them when an asset is created; the funds held before
//! that, or whose figure the provider lacked, are read here, on demand, and
//! the figure is kept on the asset (`metadata.profile.expenseRatio`), where
//! enrichment puts it. Nothing else of the asset is touched.

use std::collections::HashSet;
use std::time::Duration;

use chrono::NaiveDate;
use log::warn;
use serde::Serialize;
use serde_json::{Map, Value};

use super::envelopes_fiscal_service::{may_be_fund, provider_ongoing_charges_pct};
use super::envelopes_overview::can_hold_envelope;
use super::envelopes_service::EnvelopeService;
use super::envelopes_traits::EnvelopeServiceTrait;
use crate::assets::{Asset, QuoteMode};
use crate::errors::Result;
use crate::portfolio::holdings::HoldingType;

/// A fund the provider had no figure for is asked again after this long.
pub const PROVIDER_RECHECK_DAYS: i64 = 30;
/// At most this many funds are asked per call, one after the other.
pub const PROVIDER_FUNDS_PER_CALL: usize = 25;
const PROVIDER_TIMEOUT: Duration = Duration::from_secs(20);
const CHECKED_AT: &str = "expenseRatioCheckedAt";
const EXPENSE_RATIO: &str = "expenseRatio";

/// What a read of the provider's ongoing charges found.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderChargesRead {
    /// Funds whose ongoing charges the provider gave.
    pub read: usize,
    /// Funds the provider has no figure for (asked again in 30 days).
    pub not_found: usize,
    /// Funds whose read failed (network, provider error): asked again next time.
    pub failed: usize,
}

/// When the provider was last asked for the asset's ongoing charges.
fn checked_on(asset: &Asset) -> Option<NaiveDate> {
    let text = asset
        .metadata
        .as_ref()?
        .get("profile")?
        .get(CHECKED_AT)?
        .as_str()?;
    NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()
}

/// Whether the provider should be asked for this asset's ongoing charges:
/// a fund priced by the market, whose charges are neither known nor were
/// asked for in the last 30 days.
pub fn needs_provider_charges(asset: &Asset, today: NaiveDate) -> bool {
    asset.quote_mode == QuoteMode::Market
        && may_be_fund(Some(asset), asset.instrument_type.as_ref())
        && provider_ongoing_charges_pct(asset).is_none()
        && checked_on(asset).is_none_or(|day| (today - day).num_days() >= PROVIDER_RECHECK_DAYS)
}

/// The asset's metadata with the provider's ratio (a fraction) and the day it
/// was asked; every other key is kept.
pub fn with_provider_charges(
    metadata: Option<&Value>,
    ratio: Option<f64>,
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
    if let Some(ratio) = ratio.and_then(serde_json::Number::from_f64) {
        profile.insert(EXPENSE_RATIO.to_string(), Value::Number(ratio));
    }
    profile.insert(
        CHECKED_AT.to_string(),
        Value::String(today.format("%Y-%m-%d").to_string()),
    );
    root.insert("profile".to_string(), Value::Object(profile));
    Value::Object(root)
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

        let mut outcome = ProviderChargesRead::default();
        let mut asked = 0;
        for id in ids {
            if asked >= PROVIDER_FUNDS_PER_CALL {
                break;
            }
            if entered.contains(&id) {
                continue;
            }
            let Ok(asset) = sources.assets.get_asset_by_id(&id) else {
                continue;
            };
            if !needs_provider_charges(&asset, today) {
                continue;
            }
            asked += 1;
            let profile =
                tokio::time::timeout(PROVIDER_TIMEOUT, sources.quotes.get_asset_profile(&asset))
                    .await;
            let ratio = match profile {
                Ok(Ok(profile)) => profile.expense_ratio,
                Ok(Err(error)) => {
                    warn!("Ongoing charges of {id}: the provider failed: {error}");
                    outcome.failed += 1;
                    continue;
                }
                Err(_) => {
                    warn!("Ongoing charges of {id}: the provider did not answer in time");
                    outcome.failed += 1;
                    continue;
                }
            };
            // Re-read: the asset may have been edited during the request.
            let latest = sources.assets.get_asset_by_id(&id)?;
            let metadata = with_provider_charges(latest.metadata.as_ref(), ratio, today);
            sources.assets.update_asset_metadata(&id, metadata).await?;
            if ratio.is_some() {
                outcome.read += 1;
            } else {
                outcome.not_found += 1;
            }
        }
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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

    #[test]
    fn keeps_every_other_key_and_adds_the_ratio_and_the_day() {
        let before =
            json!({"option": {"strike": 1}, "profile": {"quoteType": "ETF", "sectors": "[]"}});
        let after = with_provider_charges(Some(&before), Some(0.0022), day(2026, 12, 19));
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
        let after = with_provider_charges(None, None, day(2026, 12, 19));
        assert_eq!(
            after,
            json!({"profile": {"expenseRatioCheckedAt": "2026-12-19"}})
        );
    }

    #[test]
    fn asks_again_after_thirty_days_only_for_unknown_market_funds() {
        let today = day(2026, 12, 19);
        let etf = |extra: Value| {
            let mut profile = json!({"quoteType": "ETF"});
            profile
                .as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            fund(Some(json!({ "profile": profile })))
        };
        assert!(needs_provider_charges(&etf(json!({})), today));
        assert!(!needs_provider_charges(
            &etf(json!({"expenseRatio": 0.002})),
            today
        ));
        assert!(!needs_provider_charges(
            &etf(json!({"expenseRatioCheckedAt": "2026-12-01"})),
            today
        ));
        assert!(needs_provider_charges(
            &etf(json!({"expenseRatioCheckedAt": "2026-11-19"})),
            today
        ));
        let stock = fund(Some(json!({"profile": {"quoteType": "EQUITY"}})));
        assert!(!needs_provider_charges(&stock, today));
        let manual = Asset {
            quote_mode: QuoteMode::Manual,
            ..etf(json!({}))
        };
        assert!(!needs_provider_charges(&manual, today));
    }
}
