//! What fees cost: the funds' ongoing charges (frais courants) and the
//! envelope's own fees, per year today and projected over 10, 20 and 30 years
//! at an assumed gross return. Informative: the return is an assumption, the
//! fees those entered or read from the market data provider. Pure.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use super::envelopes_model::EnvelopeFees;

/// The horizons of the projection, in years.
pub const PROJECTION_YEARS: [u32; 3] = [10, 20, 30];

/// The gross yearly return assumed when none is set, in percent.
pub const DEFAULT_ASSUMED_RETURN_PCT: Decimal = Decimal::from_parts(5, 0, 0, false, 0);

/// Where a fund's ongoing charges come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ChargesSource {
    /// Entered by the user on the asset page.
    User,
    /// Read from the market data provider's profile (expense ratio).
    Provider,
}

/// One fund position of an account. Amounts in euros.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FundPosition {
    pub asset_id: String,
    pub name: Option<String>,
    pub symbol: Option<String>,
    pub value: Decimal,
    /// Frais courants, percent per year; `None` when unknown.
    pub ongoing_charges_pct: Option<Decimal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<ChargesSource>,
}

impl FundPosition {
    pub fn yearly_cost(&self) -> Option<Decimal> {
        self.ongoing_charges_pct
            .map(|rate| self.value.max(Decimal::ZERO) * rate / Decimal::from(100))
    }
}

/// What an account's fees are computed from. Amounts in euros.
#[derive(Debug, Clone, PartialEq)]
pub struct FeeInput {
    /// The account's whole value (positions and cash).
    pub value: Decimal,
    pub positions: Vec<FundPosition>,
    pub fees: EnvelopeFees,
    /// The fixed custody fee, already in euros (`fees` holds it in the
    /// account's currency).
    pub custody_fee_amount: Option<Decimal>,
    /// Versements of the last 12 months, for the fees on versement.
    pub versements_last_year: Option<Decimal>,
}

/// The value after `years` with and without the fees, and the difference.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeeProjection {
    pub years: u32,
    pub without_fees: Decimal,
    pub with_fees: Decimal,
    /// What the fees cost over the period: fees paid and the growth they
    /// would have made.
    pub cost: Decimal,
}

/// Why a fee figure reads as it does. Informative only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FeeNote {
    /// Some positions have no known ongoing charges: they count as 0.
    ChargesUnknownForSome,
    /// No envelope fee is entered.
    NoEnvelopeFees,
    /// Fees on versement depend on future versements: shown for the last 12
    /// months, left out of the projection.
    DepositFeesNotProjected,
    /// Arbitrage fees depend on how often one switches: left out.
    ArbitrationNotCounted,
}

/// An account's fees. Amounts in euros, rounded to the cent.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeeEstimate {
    /// Recurring fees of one year at today's value: funds, management and
    /// custody.
    pub yearly_total: Decimal,
    pub fund_charges: Decimal,
    pub management: Decimal,
    pub custody: Decimal,
    /// Fees on the versements of the last 12 months, when a rate is entered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deposit_fees_last_year: Option<Decimal>,
    /// `yearly_total` over the value, in percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effective_rate_pct: Option<Decimal>,
    /// Value of the positions whose ongoing charges are known, and unknown.
    pub positions_known_value: Decimal,
    pub positions_unknown_value: Decimal,
    pub positions_unknown_count: usize,
    pub projections: Vec<FeeProjection>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<FeeNote>,
}

/// The value after `years` of a gross return of `return_pct` per year, the
/// fees of `fee_rate_pct` per year coming off each year's value and a fixed
/// `fixed_yearly` fee paid at each year's end. Never below zero.
pub fn project(
    value: Decimal,
    return_pct: Decimal,
    fee_rate_pct: Decimal,
    fixed_yearly: Decimal,
    years: u32,
) -> Decimal {
    let growth = Decimal::ONE + return_pct / Decimal::from(100);
    let keep = Decimal::ONE - fee_rate_pct / Decimal::from(100);
    let mut current = value.max(Decimal::ZERO);
    for _ in 0..years {
        // Rounded each year far below the cent: decimal products lose their
        // last digits differently with the scale of their inputs (0.6 or
        // 0.600), which must not move a projection by a cent.
        current = (current * growth * keep - fixed_yearly)
            .max(Decimal::ZERO)
            .round_dp(10);
    }
    current
}

/// The fees of one account, at an assumed gross return of `return_pct`.
pub fn estimate_fees(input: &FeeInput, return_pct: Decimal) -> FeeEstimate {
    let hundred = Decimal::from(100);
    let value = input.value.max(Decimal::ZERO);
    let mut notes = Vec::new();

    let mut fund_charges = Decimal::ZERO;
    let mut known = Decimal::ZERO;
    let mut unknown = Decimal::ZERO;
    let mut unknown_count = 0;
    for position in &input.positions {
        match position.yearly_cost() {
            Some(cost) => {
                fund_charges += cost;
                known += position.value.max(Decimal::ZERO);
            }
            None => {
                unknown += position.value.max(Decimal::ZERO);
                unknown_count += 1;
            }
        }
    }
    if unknown_count > 0 {
        notes.push(FeeNote::ChargesUnknownForSome);
    }

    let fees = &input.fees;
    if fees.is_empty() {
        notes.push(FeeNote::NoEnvelopeFees);
    }
    let management = fees
        .management_fee_pct
        .map(|rate| value * rate / hundred)
        .unwrap_or_default();
    let custody_pct = fees
        .custody_fee_pct
        .map(|rate| value * rate / hundred)
        .unwrap_or_default();
    let custody_fixed = input.custody_fee_amount.unwrap_or_default();
    let custody = custody_pct + custody_fixed;
    let deposit_fees_last_year = fees.deposit_fee_pct.map(|rate| {
        input
            .versements_last_year
            .unwrap_or_default()
            .max(Decimal::ZERO)
            * rate
            / hundred
    });
    if fees.deposit_fee_pct.is_some() {
        notes.push(FeeNote::DepositFeesNotProjected);
    }
    if fees.arbitration_fee_pct.is_some() || fees.arbitration_fee_amount.is_some() {
        notes.push(FeeNote::ArbitrationNotCounted);
    }

    let yearly_total = fund_charges + management + custody;
    // The proportional fees as one rate on the whole value, the fixed custody
    // fee apart.
    let proportional = fund_charges + management + custody_pct;
    let fee_rate_pct = if value > Decimal::ZERO {
        proportional / value * hundred
    } else {
        Decimal::ZERO
    };
    let projections = PROJECTION_YEARS
        .iter()
        .map(|&years| {
            let without_fees =
                project(value, return_pct, Decimal::ZERO, Decimal::ZERO, years).round_dp(2);
            let with_fees =
                project(value, return_pct, fee_rate_pct, custody_fixed, years).round_dp(2);
            // The cost is the difference of the two amounts shown, to the cent.
            FeeProjection {
                years,
                without_fees,
                with_fees,
                cost: without_fees - with_fees,
            }
        })
        .collect();

    FeeEstimate {
        yearly_total: yearly_total.round_dp(2),
        fund_charges: fund_charges.round_dp(2),
        management: management.round_dp(2),
        custody: custody.round_dp(2),
        deposit_fees_last_year: deposit_fees_last_year.map(|fee| fee.round_dp(2)),
        effective_rate_pct: (value > Decimal::ZERO)
            .then(|| (yearly_total / value * hundred).round_dp(3)),
        positions_known_value: known.round_dp(2),
        positions_unknown_value: unknown.round_dp(2),
        positions_unknown_count: unknown_count,
        projections,
        notes,
    }
}
