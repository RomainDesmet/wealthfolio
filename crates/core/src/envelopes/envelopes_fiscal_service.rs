//! Reads what « Fiscalité et frais » needs (valuations, positions, ongoing
//! charges, last year's versements), converts it to euros, and hands it to
//! [`build_fiscal_overview`].

use std::collections::HashMap;
use std::str::FromStr;

use chrono::{Duration, TimeZone, Utc};
use log::warn;
use rust_decimal::Decimal;

use super::envelopes_compute::{pro_rata_basis, versements, BasisDay};
use super::envelopes_fees::FundPosition;
use super::envelopes_fiscal::{
    build_fiscal_overview, AccountFiscalData, AssetOngoingCharges, FiscalInputs, FiscalOverview,
    FiscalSettings,
};
use super::envelopes_fiscal_traits::EnvelopeFiscalSources;
use super::envelopes_model::{EnvelopeType, RULES_CURRENCY};
use super::envelopes_overview::can_hold_envelope;
use super::envelopes_service::EnvelopeService;
use super::envelopes_tax::TaxRegime;
use super::envelopes_traits::EnvelopeServiceTrait;
use crate::accounts::Account;
use crate::assets::{Asset, InstrumentType};
use crate::errors::{Error, Result, ValidationError};
use crate::portfolio::economic_events::BasisStatus;
use crate::portfolio::holdings::HoldingType;
use crate::utils::time_utils::activity_date_in_tz;

fn invalid(message: impl Into<String>) -> Error {
    Error::Validation(ValidationError::InvalidInput(message.into()))
}

/// The provider's expense ratio stored on the asset by profile enrichment, as
/// a fraction (`0.0022` is 0,22 %), in percent.
pub fn provider_ongoing_charges_pct(asset: &Asset) -> Option<Decimal> {
    let ratio = asset
        .metadata
        .as_ref()?
        .get("profile")?
        .get("expenseRatio")?;
    let fraction = match ratio {
        serde_json::Value::Number(n) => Decimal::from_str(&n.to_string()).ok()?,
        serde_json::Value::String(s) => Decimal::from_str(s).ok()?,
        _ => return None,
    };
    (fraction >= Decimal::ZERO && fraction < Decimal::ONE)
        .then(|| (fraction * Decimal::from(100)).round_dp(4).normalize())
}

/// Whether a valuation's cost basis can be trusted: unknown even in part,
/// the gain would be counted on the whole value of the positions it lacks.
pub(super) fn basis_status_known(status: BasisStatus, has_positions: bool) -> bool {
    !has_positions || !matches!(status, BasisStatus::Unknown | BasisStatus::PartialUnknown)
}

/// Whether a position of an assurance-vie is its fonds euros (or its actif
/// général), by its name: the app has no other mark for it.
pub(super) fn is_euro_fund(name: Option<&str>) -> bool {
    let Some(name) = name else {
        return false;
    };
    let name = name.to_lowercase();
    [
        "fonds euro",
        "fonds en euro",
        "fond euro",
        "fonds €",
        "actif général",
    ]
    .iter()
    .any(|mark| name.contains(mark))
}

/// Whether a position is a fund whose ongoing charges matter: not a stock,
/// a crypto-actif, a bond or an option, as far as the asset tells.
pub(super) fn may_be_fund(asset: Option<&Asset>, instrument_type: Option<&InstrumentType>) -> bool {
    if matches!(
        instrument_type,
        Some(
            InstrumentType::Crypto
                | InstrumentType::Fx
                | InstrumentType::Option
                | InstrumentType::Metal
                | InstrumentType::Bond
        )
    ) {
        return false;
    }
    let quote_type = asset
        .and_then(|asset| asset.metadata.as_ref())
        .and_then(|m| {
            m.get("profile")?
                .get("quoteType")?
                .as_str()
                .map(str::to_string)
        });
    !matches!(
        quote_type
            .as_deref()
            .map(str::to_ascii_uppercase)
            .as_deref(),
        Some("EQUITY")
    )
}

fn validate_pct(pct: Option<Decimal>) -> Result<()> {
    if pct.is_some_and(|pct| pct < Decimal::ZERO || pct > Decimal::from(20)) {
        return Err(invalid("ongoingChargesPct must be between 0 and 20 (%)"));
    }
    Ok(())
}

impl EnvelopeService {
    /// The versements still in the account once each withdrawal took out its
    /// capital share, from its daily history, in euros. `None` when the
    /// history cannot tell (no value at a withdrawal, a missing rate).
    fn withdrawal_basis(&self, account_id: &str, currency: &str) -> Option<Decimal> {
        let history = match self
            .valuation_service
            .get_historical_valuations(account_id, None, None)
        {
            Ok(history) => history,
            Err(error) => {
                warn!("Envelope tax: no history for an account: {error}");
                return None;
            }
        };
        let mut days: Vec<BasisDay> = history
            .iter()
            .map(|day| BasisDay {
                date: day.valuation_date,
                net_contribution: day.net_contribution,
                value: day.total_value,
            })
            .collect();
        days.sort_by_key(|day| day.date);
        pro_rata_basis(&days, &|amount, date| {
            self.to_euros(amount, currency, Some(date))
        })
    }

    /// Latent tax and fees need the positions, the assets and a place to
    /// keep the ongoing charges entered.
    pub fn with_fiscal_sources(mut self, sources: EnvelopeFiscalSources) -> Self {
        self.fiscal = Some(sources);
        self
    }

    pub(super) fn fiscal_sources(&self) -> Result<&EnvelopeFiscalSources> {
        self.fiscal
            .as_ref()
            .ok_or_else(|| Error::Unexpected("Latent tax and fees are not configured".to_string()))
    }

    pub(super) fn base_currency(&self) -> Result<String> {
        let sources = self.fiscal_sources()?;
        Ok(sources
            .base_currency
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone())
    }

    pub(super) fn ongoing_charges(&self, asset_id: &str) -> Result<AssetOngoingCharges> {
        let sources = self.fiscal_sources()?;
        let asset = sources.assets.get_asset_by_id(asset_id)?;
        Ok(AssetOngoingCharges::new(
            asset.id.clone(),
            sources.repository.get_ongoing_charges(&asset.id)?,
            provider_ongoing_charges_pct(&asset),
        ))
    }

    pub(super) async fn store_ongoing_charges(
        &self,
        asset_id: &str,
        pct: Option<Decimal>,
    ) -> Result<AssetOngoingCharges> {
        validate_pct(pct)?;
        let sources = self.fiscal_sources()?;
        // Refuse an asset that does not exist.
        let asset = sources.assets.get_asset_by_id(asset_id)?;
        sources
            .repository
            .set_ongoing_charges(&asset.id, pct.map(|p| p.normalize()))
            .await?;
        self.ongoing_charges(&asset.id)
    }

    pub(super) async fn store_fiscal_settings(
        &self,
        settings: FiscalSettings,
    ) -> Result<FiscalSettings> {
        settings.validate()?;
        let sources = self.fiscal_sources()?;
        sources.repository.save_fiscal_settings(settings).await?;
        sources.repository.get_fiscal_settings()
    }

    pub(super) async fn fiscal_overview(
        &self,
        assumed_return_pct: Option<Decimal>,
    ) -> Result<FiscalOverview> {
        let sources = self.fiscal_sources()?.clone();
        let base_currency = self.base_currency()?;
        let today = self.today();
        let tz = self.user_timezone();
        let mut settings = sources.repository.get_fiscal_settings()?;
        if let Some(pct) = assumed_return_pct {
            settings.assumed_return_pct = pct;
        }
        settings.validate()?;

        let accounts: Vec<Account> = self
            .account_service
            .get_all_accounts()?
            .into_iter()
            .filter(|account| can_hold_envelope(account) && account.is_active)
            .collect();
        let envelopes = self.repository.list_envelopes()?;
        let rules = self.repository.list_rules()?;
        let ids: Vec<String> = accounts.iter().map(|a| a.id.clone()).collect();
        let valuations = if ids.is_empty() {
            Vec::new()
        } else {
            self.valuation_service.get_latest_valuations(&ids)?
        };

        // Versements of the last 12 months, where a fee on versement applies.
        let with_deposit_fee: Vec<String> = envelopes
            .iter()
            .filter(|e| e.facts.fees.deposit_fee_pct.is_some() && ids.contains(&e.account_id))
            .map(|e| e.account_id.clone())
            .collect();
        let year_ago = today - Duration::days(365);
        let mut versements_last_year: HashMap<String, Decimal> = HashMap::new();
        if !with_deposit_fee.is_empty() {
            let since = tz
                .from_local_datetime(&year_ago.and_hms_opt(0, 0, 0).unwrap_or_default())
                .earliest()
                .map(|instant| instant.with_timezone(&Utc));
            let flows = self
                .activities
                .get_envelope_flow_activities(&with_deposit_fee, since)?;
            for activity in versements(&flows) {
                let date = activity_date_in_tz(activity.activity_instant, tz);
                if date <= year_ago {
                    continue;
                }
                if let Some(euros) = activity
                    .amount
                    .and_then(|amount| self.to_euros(amount, &activity.currency, Some(date)))
                {
                    *versements_last_year
                        .entry(activity.account_id.clone())
                        .or_default() += euros;
                }
            }
        }

        let entered: HashMap<String, Decimal> = sources
            .repository
            .list_ongoing_charges()?
            .into_iter()
            .collect();
        let mut assets: HashMap<String, Option<Asset>> = HashMap::new();
        let mut data: HashMap<String, AccountFiscalData> = HashMap::new();
        let mut unconverted = Vec::new();
        let mut positions_unavailable = Vec::new();
        for valuation in valuations {
            let Some(account) = accounts.iter().find(|a| a.id == valuation.account_id) else {
                continue;
            };
            let currency = valuation.account_currency.as_str();
            let euros = |amount: Decimal| self.to_euros(amount, currency, None);
            let (Some(value), Some(positions_value), Some(net_contribution)) = (
                euros(valuation.total_value),
                euros(valuation.investment_market_value),
                euros(valuation.net_contribution),
            ) else {
                unconverted.push(account.id.clone());
                continue;
            };
            let has_positions = !valuation.investment_market_value.is_zero();
            let cost_basis_partly_unknown =
                has_positions && valuation.basis_status == BasisStatus::PartialUnknown;
            let cost_basis = if basis_status_known(valuation.basis_status, has_positions) {
                euros(valuation.cost_basis)
            } else {
                None
            };
            let envelope = envelopes.iter().find(|e| e.account_id == account.id);
            let envelope_type = envelope.map(|e| e.facts.envelope_type);
            // Taxed on a withdrawal: the versements still in the envelope,
            // each withdrawal having taken out its capital share only.
            let withdrawal_basis = match envelope_type {
                Some(kind) if TaxRegime::of(kind) == TaxRegime::GainOnWithdrawal => {
                    self.withdrawal_basis(&account.id, currency)
                }
                _ => None,
            };
            let custody_fee_amount = envelope
                .and_then(|e| e.facts.fees.custody_fee_amount)
                .and_then(|amount| self.to_euros(amount, &account.currency, None));

            let mut positions = Vec::new();
            let mut euro_fund_value = Decimal::ZERO;
            if !valuation.investment_market_value.is_zero() {
                match sources
                    .holdings
                    .get_holdings(&account.id, &base_currency)
                    .await
                {
                    Ok(holdings) => {
                        for holding in holdings {
                            let in_euros = || {
                                holding.market_value.base.and_then(|base| {
                                    if base_currency.eq_ignore_ascii_case(RULES_CURRENCY) {
                                        Some(base)
                                    } else {
                                        self.to_euros(base, &base_currency, None)
                                    }
                                })
                            };
                            if envelope_type == Some(EnvelopeType::AssuranceVie)
                                && holding.holding_type != HoldingType::Cash
                                && is_euro_fund(
                                    holding.instrument.as_ref().and_then(|i| i.name.as_deref()),
                                )
                            {
                                euro_fund_value += in_euros().unwrap_or_default();
                            }
                            if holding.holding_type != HoldingType::Security {
                                continue;
                            }
                            let Some(instrument) = holding.instrument.as_ref() else {
                                continue;
                            };
                            let asset = assets
                                .entry(instrument.id.clone())
                                .or_insert_with(|| {
                                    sources.assets.get_asset_by_id(&instrument.id).ok()
                                })
                                .as_ref();
                            let user_pct = entered.get(&instrument.id).copied();
                            let provider_pct = asset.and_then(provider_ongoing_charges_pct);
                            if user_pct.is_none()
                                && provider_pct.is_none()
                                && !may_be_fund(asset, instrument.instrument_type.as_ref())
                            {
                                continue;
                            }
                            let Some(value) = in_euros() else {
                                continue;
                            };
                            let charges = AssetOngoingCharges::new(
                                instrument.id.clone(),
                                user_pct,
                                provider_pct,
                            );
                            positions.push(FundPosition {
                                asset_id: instrument.id.clone(),
                                name: instrument.name.clone(),
                                symbol: Some(instrument.symbol.clone()),
                                value,
                                ongoing_charges_pct: charges.effective_pct,
                                source: charges.source,
                            });
                        }
                    }
                    Err(error) => {
                        warn!(
                            "Envelope fees: positions of account {} unavailable: {}",
                            account.id, error
                        );
                        positions_unavailable.push(account.id.clone());
                    }
                }
            }
            // Assurance-vie: the cash of the contract is its fonds euros,
            // with the positions named so.
            let euro_fund_share = (envelope_type == Some(EnvelopeType::AssuranceVie)
                && value > Decimal::ZERO)
                .then(|| {
                    let cash = euros(valuation.cash_balance).unwrap_or_default();
                    ((cash.max(Decimal::ZERO) + euro_fund_value) / value).min(Decimal::ONE)
                });
            data.insert(
                account.id.clone(),
                AccountFiscalData {
                    valued_on: valuation.valuation_date,
                    value,
                    positions_value,
                    net_contribution,
                    withdrawal_basis,
                    cost_basis,
                    cost_basis_partly_unknown,
                    euro_fund_share,
                    foreign_currency: !currency.eq_ignore_ascii_case(RULES_CURRENCY),
                    positions,
                    custody_fee_amount,
                    versements_last_year: versements_last_year.get(&account.id).copied(),
                },
            );
        }

        let inputs = FiscalInputs {
            accounts: &accounts,
            envelopes: &envelopes,
            rules: &rules,
            today,
            settings,
            data: &data,
            unconverted: &unconverted,
            positions_unavailable: &positions_unavailable,
        };
        let to_base = |euros: Decimal| -> Option<Decimal> {
            if base_currency.eq_ignore_ascii_case(RULES_CURRENCY) {
                Some(euros)
            } else {
                self.fx_service
                    .convert_currency(euros, RULES_CURRENCY, &base_currency)
                    .ok()
            }
        };
        Ok(build_fiscal_overview(&inputs, &base_currency, &to_base))
    }
}
