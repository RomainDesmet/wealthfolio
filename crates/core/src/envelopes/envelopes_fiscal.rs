//! « Fiscalité et frais » of every account: its latent tax, its value after
//! that tax, what its next milestone changes, and what its fees cost. Built
//! from data already read and converted to euros, so it is tested without a
//! database.

use std::collections::HashMap;

use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use super::envelopes_compute::seniority;
use super::envelopes_fees::{
    estimate_fees, ChargesSource, FeeEstimate, FeeInput, FeeProjection, FundPosition,
    DEFAULT_ASSUMED_RETURN_PCT, PROJECTION_YEARS,
};
use super::envelopes_model::{
    rules_in_force, AccountEnvelope, EnvelopeAccountSummary, EnvelopeRule, EnvelopeType, Seniority,
    RULES_CURRENCY,
};
use super::envelopes_tax::{estimate_latent_taxes, Household, LatentTax, TaxInput, TaxRegime};
use crate::accounts::{Account, TrackingMode};

/// The household and the return assumption the tab is computed with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FiscalSettings {
    pub household: Household,
    /// Gross yearly return assumed for the fee projection, in percent.
    pub assumed_return_pct: Decimal,
}

impl Default for FiscalSettings {
    fn default() -> Self {
        Self {
            household: Household::Single,
            assumed_return_pct: DEFAULT_ASSUMED_RETURN_PCT,
        }
    }
}

impl FiscalSettings {
    pub fn validate(&self) -> crate::errors::Result<()> {
        if self.assumed_return_pct < Decimal::from(-50)
            || self.assumed_return_pct > Decimal::from(50)
        {
            return Err(crate::errors::Error::Validation(
                crate::errors::ValidationError::InvalidInput(
                    "assumedReturnPct must be between -50 and 50 (%)".to_string(),
                ),
            ));
        }
        Ok(())
    }
}

/// A fund's ongoing charges as the asset page shows them: the value entered,
/// the provider's, and the one used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetOngoingCharges {
    pub asset_id: String,
    /// Entered on the asset page, percent per year.
    pub user_pct: Option<Decimal>,
    /// The provider's expense ratio, percent per year.
    pub provider_pct: Option<Decimal>,
    /// What the fee scanner uses: the entered value, else the provider's.
    pub effective_pct: Option<Decimal>,
    pub source: Option<ChargesSource>,
}

impl AssetOngoingCharges {
    pub fn new(asset_id: String, user_pct: Option<Decimal>, provider_pct: Option<Decimal>) -> Self {
        let (effective_pct, source) = match (user_pct, provider_pct) {
            (Some(user), _) => (Some(user), Some(ChargesSource::User)),
            (None, Some(provider)) => (Some(provider), Some(ChargesSource::Provider)),
            (None, None) => (None, None),
        };
        Self {
            asset_id,
            user_pct,
            provider_pct,
            effective_pct,
            source,
        }
    }
}

/// An account's figures, read and converted to euros by the service.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AccountFiscalData {
    pub valued_on: NaiveDate,
    /// Whole value: positions and cash.
    pub value: Decimal,
    /// Market value of the positions alone.
    pub positions_value: Decimal,
    pub net_contribution: Decimal,
    /// The versements still in the envelope once each withdrawal took out
    /// its capital share ([`pro_rata_basis`]); `None` when the value at a
    /// withdrawal is not known.
    ///
    /// [`pro_rata_basis`]: super::envelopes_compute::pro_rata_basis
    pub withdrawal_basis: Option<Decimal>,
    /// Cost basis of the positions; `None` when the app does not know it,
    /// even in part.
    pub cost_basis: Option<Decimal>,
    /// Part of the positions' cost basis is unknown.
    pub cost_basis_partly_unknown: bool,
    /// Assurance-vie: the fonds euros' share of the contract, 0 to 1.
    pub euro_fund_share: Option<Decimal>,
    /// The account is kept in another currency than the euro.
    pub foreign_currency: bool,
    pub positions: Vec<FundPosition>,
    /// The fixed custody fee in euros.
    pub custody_fee_amount: Option<Decimal>,
    pub versements_last_year: Option<Decimal>,
}

/// Why an account's figures are partial. Informative only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FiscalNote {
    /// No valuation yet.
    NoValuation,
    /// The account's amounts could not be converted to euros.
    ConversionMissing,
    /// The account tracks holdings only: its versements are not known.
    HoldingsTracked,
    /// The positions could not be read: fund charges are left out.
    PositionsUnavailable,
    /// The value at a withdrawal is not known: the versements still in the
    /// envelope are the net versements, which overstate the gain.
    BasisUncertain,
    /// Part of the positions' cost basis is unknown: no gain is estimated.
    BasisPartlyUnknown,
    /// Kept in another currency: the cost basis is converted at today's rate,
    /// not at each purchase's, as the tax counts it.
    ConvertedAtTodaysRate,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountFiscal {
    pub account: EnvelopeAccountSummary,
    /// `None`: no confirmed envelope yet (fees only).
    pub envelope_type: Option<EnvelopeType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub holder: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seniority: Option<Seniority>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valued_on: Option<NaiveDate>,
    /// Amounts in euros.
    pub value: Option<Decimal>,
    pub net_contribution: Option<Decimal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tax: Option<LatentTax>,
    /// `value - tax.total`.
    pub net_after_tax: Option<Decimal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fees: Option<FeeEstimate>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<FiscalNote>,
}

/// A position and what its ongoing charges cost per year.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeeLine {
    pub account_id: String,
    pub account_name: String,
    #[serde(flatten)]
    pub position: FundPosition,
    /// `None` when the charges are unknown.
    pub yearly_cost: Option<Decimal>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FiscalTotals {
    pub value: Decimal,
    pub latent_tax: Decimal,
    pub net_after_tax: Decimal,
    pub yearly_fees: Decimal,
    pub projections: Vec<FeeProjection>,
    /// Positions whose ongoing charges are unknown.
    pub unknown_charges_count: usize,
    pub unknown_charges_value: Decimal,
}

/// The « Enveloppes » tab: every active account with a valuation. Amounts in
/// euros.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FiscalOverview {
    pub today: NaiveDate,
    pub currency: String,
    pub settings: FiscalSettings,
    pub accounts: Vec<AccountFiscal>,
    pub totals: FiscalTotals,
    /// The positions whose charges cost the most per year, then those whose
    /// charges are unknown, by value.
    pub fee_lines: Vec<FeeLine>,
    /// The base currency and the total latent tax in it, for the net worth.
    pub base_currency: String,
    pub latent_tax_base: Option<Decimal>,
}

/// What [`build_fiscal_overview`] reads.
pub struct FiscalInputs<'a> {
    /// Active accounts that can hold an envelope.
    pub accounts: &'a [Account],
    pub envelopes: &'a [AccountEnvelope],
    pub rules: &'a [EnvelopeRule],
    pub today: NaiveDate,
    pub settings: FiscalSettings,
    /// Per account; an account without data has no valuation (or could not
    /// be converted, when listed in `unconverted`).
    pub data: &'a HashMap<String, AccountFiscalData>,
    pub unconverted: &'a [String],
    pub positions_unavailable: &'a [String],
}

/// How many fee lines the tab and the assistant list, once filtered.
pub const FEE_LINES: usize = 12;

fn holder_key(holder: Option<&str>) -> Option<String> {
    holder
        .map(|holder| holder.trim().to_lowercase())
        .filter(|holder| !holder.is_empty())
}

fn summary(account: &Account) -> EnvelopeAccountSummary {
    EnvelopeAccountSummary {
        id: account.id.clone(),
        name: account.name.clone(),
        account_type: account.account_type.clone(),
        currency: account.currency.clone(),
        group: account.group.clone(),
        is_active: account.is_active,
    }
}

/// What was put in, for the envelope's regime: the versements still in the
/// envelope on a withdrawal, the positions' cost basis for unrealised gains.
fn tax_input(
    account: &Account,
    envelope: &AccountEnvelope,
    data: &AccountFiscalData,
    notes: &mut Vec<FiscalNote>,
) -> TaxInput {
    let regime = TaxRegime::of(envelope.facts.envelope_type);
    let (taxable_value, basis) = match regime {
        TaxRegime::UnrealizedGains => {
            if data.cost_basis_partly_unknown {
                notes.push(FiscalNote::BasisPartlyUnknown);
            }
            if data.foreign_currency && data.cost_basis.is_some() {
                notes.push(FiscalNote::ConvertedAtTodaysRate);
            }
            (data.positions_value, data.cost_basis)
        }
        _ => {
            // An account tracking holdings records no versement: its net
            // contribution of 0 says nothing.
            let unknown =
                account.tracking_mode == TrackingMode::Holdings && data.net_contribution.is_zero();
            if unknown {
                notes.push(FiscalNote::HoldingsTracked);
            }
            let basis = match (regime, data.withdrawal_basis) {
                (TaxRegime::GainOnWithdrawal, Some(basis)) => basis,
                (TaxRegime::GainOnWithdrawal, None) => {
                    if !unknown {
                        notes.push(FiscalNote::BasisUncertain);
                    }
                    data.net_contribution.max(Decimal::ZERO)
                }
                _ => data.net_contribution,
            };
            (data.value, (!unknown).then_some(basis))
        }
    };
    TaxInput {
        account_id: account.id.clone(),
        envelope_type: envelope.facts.envelope_type,
        holder_key: holder_key(envelope.facts.holder.as_deref()),
        seniority_start: envelope.facts.seniority_start(),
        taxable_value,
        basis,
        euro_fund_share: data.euro_fund_share,
    }
}

pub fn build_fiscal_overview(
    inputs: &FiscalInputs<'_>,
    base_currency: &str,
    to_base: &dyn Fn(Decimal) -> Option<Decimal>,
) -> FiscalOverview {
    let return_pct = inputs.settings.assumed_return_pct;
    let envelope_of = |id: &str| inputs.envelopes.iter().find(|e| e.account_id == id);

    // Every account with an envelope and a valuation is taxed together: the
    // assurance-vie allowance and the crypto exemption are the household's.
    let mut tax_inputs = Vec::new();
    let mut tax_index: HashMap<String, usize> = HashMap::new();
    let mut account_notes: HashMap<String, Vec<FiscalNote>> = HashMap::new();
    for account in inputs.accounts {
        let notes = account_notes.entry(account.id.clone()).or_default();
        let Some(data) = inputs.data.get(&account.id) else {
            notes.push(if inputs.unconverted.contains(&account.id) {
                FiscalNote::ConversionMissing
            } else {
                FiscalNote::NoValuation
            });
            continue;
        };
        if inputs.positions_unavailable.contains(&account.id) {
            notes.push(FiscalNote::PositionsUnavailable);
        }
        if let Some(envelope) = envelope_of(&account.id) {
            tax_index.insert(account.id.clone(), tax_inputs.len());
            tax_inputs.push(tax_input(account, envelope, data, notes));
        }
    }
    let taxes = estimate_latent_taxes(
        &tax_inputs,
        inputs.rules,
        inputs.settings.household,
        inputs.today,
    );

    let mut accounts = Vec::new();
    let mut fee_lines = Vec::new();
    for account in inputs.accounts {
        let envelope = envelope_of(&account.id);
        let data = inputs.data.get(&account.id);
        let tax = tax_index.get(&account.id).map(|&i| taxes[i].clone());
        let fees = data.map(|data| {
            estimate_fees(
                &FeeInput {
                    value: data.value,
                    positions: data.positions.clone(),
                    fees: envelope.map(|e| e.facts.fees.clone()).unwrap_or_default(),
                    custody_fee_amount: data.custody_fee_amount,
                    versements_last_year: data.versements_last_year,
                },
                return_pct,
            )
        });
        if let Some(data) = data {
            for position in &data.positions {
                fee_lines.push(FeeLine {
                    account_id: account.id.clone(),
                    account_name: account.name.clone(),
                    yearly_cost: position.yearly_cost().map(|cost| cost.round_dp(2)),
                    position: FundPosition {
                        value: position.value.round_dp(2),
                        ..position.clone()
                    },
                });
            }
        }
        let seniority = envelope.and_then(|envelope| {
            envelope.facts.seniority_start().map(|since| {
                let in_force =
                    rules_in_force(inputs.rules, envelope.facts.envelope_type, inputs.today);
                seniority(since, inputs.today, &in_force)
            })
        });
        let value = data.map(|data| data.value.round_dp(2));
        accounts.push(AccountFiscal {
            account: summary(account),
            envelope_type: envelope.map(|e| e.facts.envelope_type),
            holder: envelope.and_then(|e| e.facts.holder.clone()),
            seniority,
            valued_on: data.map(|data| data.valued_on),
            value,
            net_contribution: data.map(|data| data.net_contribution.round_dp(2)),
            net_after_tax: value
                .map(|value| value - tax.as_ref().map(|t| t.total).unwrap_or_default()),
            tax,
            fees,
            notes: account_notes.remove(&account.id).unwrap_or_default(),
        });
    }

    let value: Decimal = accounts.iter().filter_map(|a| a.value).sum();
    let latent_tax: Decimal = accounts
        .iter()
        .filter_map(|a| a.tax.as_ref().map(|t| t.total))
        .sum();
    let yearly_fees: Decimal = accounts
        .iter()
        .filter_map(|a| a.fees.as_ref().map(|f| f.yearly_total))
        .sum();
    let projections = PROJECTION_YEARS
        .iter()
        .map(|&years| {
            let of = |pick: fn(&FeeProjection) -> Decimal| -> Decimal {
                accounts
                    .iter()
                    .filter_map(|a| a.fees.as_ref())
                    .filter_map(|f| f.projections.iter().find(|p| p.years == years))
                    .map(pick)
                    .sum()
            };
            FeeProjection {
                years,
                without_fees: of(|p| p.without_fees),
                with_fees: of(|p| p.with_fees),
                cost: of(|p| p.cost),
            }
        })
        .collect();
    let unknown: Vec<&FeeLine> = fee_lines
        .iter()
        .filter(|line| line.yearly_cost.is_none())
        .collect();
    let totals = FiscalTotals {
        value,
        latent_tax,
        net_after_tax: value - latent_tax,
        yearly_fees,
        projections,
        unknown_charges_count: unknown.len(),
        unknown_charges_value: unknown.iter().map(|line| line.position.value).sum(),
    };

    // Heaviest known charges first, then the unknown ones by value: those are
    // the lines worth filling in.
    fee_lines.sort_by(|a, b| match (a.yearly_cost, b.yearly_cost) {
        (Some(x), Some(y)) => y.cmp(&x),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => b.position.value.cmp(&a.position.value),
    });

    FiscalOverview {
        today: inputs.today,
        currency: RULES_CURRENCY.to_string(),
        settings: inputs.settings.clone(),
        accounts,
        totals,
        fee_lines,
        base_currency: base_currency.to_string(),
        latent_tax_base: to_base(latent_tax).map(|tax| tax.round_dp(2)),
    }
}
