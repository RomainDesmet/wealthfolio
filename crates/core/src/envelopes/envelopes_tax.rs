//! Latent tax of each envelope: « l'impôt si tu retirais tout aujourd'hui ».
//!
//! An estimate, out of any personal situation (option for the barème, losses
//! carried forward, other rachats this year, versements made before 2017): the
//! rates, allowances and thresholds come from the dated rules, how each
//! envelope is taxed (on a withdrawal, on unrealised gains, every year, at
//! exit) from its type. Pure, so the math is tested without a database.

use std::collections::HashMap;

use chrono::NaiveDate;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use super::envelopes_compute::{add_months_clamped, whole_months_between};
use super::envelopes_model::{rules_in_force, EnvelopeRule, EnvelopeRuleKind, EnvelopeType};

/// How an envelope's gains are taxed, by its type. The law's structure, not a
/// figure: the figures are dated rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TaxRegime {
    /// The gain is taxed when it leaves the envelope: value minus the net
    /// versements (PEA, PEA-PME, assurance-vie, and the livrets, whose rates
    /// are 0).
    GainOnWithdrawal,
    /// Only the positions' unrealised gains are left to tax: dividends,
    /// interest and gains already realised were taxed in their year (compte-
    /// titres, crypto-actifs).
    UnrealizedGains,
    /// Interest taxed every year as it is credited: nothing more on a
    /// withdrawal (CEL, PEL, compte à terme).
    TaxedEachYear,
    /// PER: taxed at exit, by the choices made at each versement (deducted or
    /// not) and the exit chosen (capital or annuity). Explained, not computed.
    AtExitNotComputed,
    /// No tax regime of its own (compte courant, other).
    NotApplicable,
}

impl TaxRegime {
    pub fn of(envelope_type: EnvelopeType) -> Self {
        match envelope_type {
            EnvelopeType::Pea
            | EnvelopeType::PeaPme
            | EnvelopeType::AssuranceVie
            | EnvelopeType::LivretA
            | EnvelopeType::Ldds
            | EnvelopeType::Lep
            | EnvelopeType::LivretJeune => TaxRegime::GainOnWithdrawal,
            EnvelopeType::Cto | EnvelopeType::CryptoWallet | EnvelopeType::CryptoPlatform => {
                TaxRegime::UnrealizedGains
            }
            EnvelopeType::Cel | EnvelopeType::Pel | EnvelopeType::CompteATerme => {
                TaxRegime::TaxedEachYear
            }
            EnvelopeType::Per => TaxRegime::AtExitNotComputed,
            EnvelopeType::CompteCourant | EnvelopeType::Other => TaxRegime::NotApplicable,
        }
    }
}

/// The household the assurance-vie allowance is counted for: one abattement
/// per foyer fiscal and per year, for all its contracts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Household {
    /// Célibataire, veuf ou divorcé.
    #[default]
    Single,
    /// Couple marié ou pacsé soumis à imposition commune.
    Couple,
}

impl Household {
    pub fn as_str(self) -> &'static str {
        match self {
            Household::Single => "SINGLE",
            Household::Couple => "COUPLE",
        }
    }

    pub fn from_code(value: &str) -> Option<Self> {
        match value.trim().to_ascii_uppercase().as_str() {
            "SINGLE" => Some(Household::Single),
            "COUPLE" => Some(Household::Couple),
            _ => None,
        }
    }
}

/// The tax figures of one envelope type on a date, from the dated rules.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaxRates {
    pub income_tax_pct: Option<Decimal>,
    pub social_charges_pct: Option<Decimal>,
    pub income_tax_after_milestone_pct: Option<Decimal>,
    pub milestone_years: Option<u32>,
    pub allowance_single: Option<Decimal>,
    pub allowance_couple: Option<Decimal>,
    pub reduced_rate_premiums_ceiling: Option<Decimal>,
    pub yearly_sales_exemption: Option<Decimal>,
    /// The latest date among the rules read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effective_from: Option<NaiveDate>,
    /// The official pages the figures were checked on, one per page.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub source_urls: Vec<String>,
}

impl TaxRates {
    pub fn in_force(rules: &[EnvelopeRule], envelope_type: EnvelopeType, on: NaiveDate) -> Self {
        let mut rates = TaxRates::default();
        for rule in rules_in_force(rules, envelope_type, on) {
            let used = match rule.kind {
                EnvelopeRuleKind::IncomeTaxPct => {
                    rates.income_tax_pct = Some(rule.value);
                    true
                }
                EnvelopeRuleKind::SocialChargesPct => {
                    rates.social_charges_pct = Some(rule.value);
                    true
                }
                EnvelopeRuleKind::IncomeTaxAfterMilestonePct => {
                    rates.income_tax_after_milestone_pct = Some(rule.value);
                    true
                }
                EnvelopeRuleKind::MilestoneYears => {
                    rates.milestone_years = rule.value.trunc().to_u32().filter(|y| *y > 0);
                    true
                }
                EnvelopeRuleKind::YearlyAllowanceSingle => {
                    rates.allowance_single = Some(rule.value);
                    true
                }
                EnvelopeRuleKind::YearlyAllowanceCouple => {
                    rates.allowance_couple = Some(rule.value);
                    true
                }
                EnvelopeRuleKind::ReducedRatePremiumsCeiling => {
                    rates.reduced_rate_premiums_ceiling = Some(rule.value);
                    true
                }
                EnvelopeRuleKind::YearlySalesExemption => {
                    rates.yearly_sales_exemption = Some(rule.value);
                    true
                }
                _ => false,
            };
            if !used {
                continue;
            }
            if rates.effective_from.is_none_or(|d| rule.effective_from > d) {
                rates.effective_from = Some(rule.effective_from);
            }
            if let Some(url) = rule.source_url {
                if !rates.source_urls.contains(&url) {
                    rates.source_urls.push(url);
                }
            }
        }
        rates
    }

    /// Both rates 0: an exempt envelope (the livrets réglementés).
    pub fn is_exempt(&self) -> bool {
        self.income_tax_pct == Some(Decimal::ZERO) && self.social_charges_pct == Some(Decimal::ZERO)
    }

    fn allowance(&self, household: Household) -> Decimal {
        match household {
            Household::Single => self.allowance_single,
            Household::Couple => self.allowance_couple.or(self.allowance_single),
        }
        .unwrap_or(Decimal::ZERO)
    }
}

/// What the latent tax of one account is computed from. Amounts in euros.
#[derive(Debug, Clone, PartialEq)]
pub struct TaxInput {
    pub account_id: String,
    pub envelope_type: EnvelopeType,
    /// Holder, trimmed and lowercased; `None` is the household's one person.
    pub holder_key: Option<String>,
    pub seniority_start: Option<NaiveDate>,
    /// What would be taxed if sold or withdrawn: the account's value
    /// (withdrawal regime) or its positions' market value (unrealised gains).
    pub taxable_value: Decimal,
    /// What was put in: the versements still in the envelope (withdrawal
    /// regime) or the positions' cost basis (unrealised gains). `None` when
    /// unknown.
    pub basis: Option<Decimal>,
    /// Assurance-vie: the share of the contract in fonds euros, 0 to 1,
    /// whose prélèvements sociaux were already taken year by year.
    pub euro_fund_share: Option<Decimal>,
}

/// Why an estimate reads as it does. Informative only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TaxNote {
    /// No opening date: counted as before the milestone, the higher figure.
    SeniorityUnknown,
    /// A PEA withdrawal before 5 years closes the plan (save the exceptions).
    ClosureBeforeMilestone,
    /// One assurance-vie abattement per household and per year, shared
    /// between the contracts past 8 years in proportion to their gains.
    AllowanceShared,
    /// The holder's premiums go beyond the reduced-rate ceiling: part of the
    /// gain takes the income tax rate.
    PremiumsAboveReducedCeiling,
    /// Assurance-vie: prélèvements sociaux on the fonds en euros are already
    /// taken every year; the estimate leaves out the fonds euros' share of
    /// the gain, estimated from their share of the contract.
    FondsEurosChargedYearly,
    /// Couple: the contract has no holder, so it is counted as its own
    /// holder for the 150 000 € of premiums; set the holder.
    HolderUnknown,
    /// Losses on other compte-titres (or other crypto-actifs) offset this
    /// account's gain: the tax is on the net gain, shared between the
    /// accounts in gain.
    LossesOffset,
    /// What was put in is unknown: nothing is computed.
    BasisUnknown,
    /// Interest is taxed every year as it is credited.
    TaxedEachYear,
    /// Both rates are 0.
    Exempt,
    /// PER: taxed at exit, depending on choices; explained only.
    AtExitNotComputed,
    /// The household's crypto-actifs together stay within the yearly exempt
    /// sales.
    WithinSalesExemption,
    /// Crypto-actifs: the gain on selling everything is the whole
    /// portfolio's, value minus total acquisition price.
    GlobalPortfolioGain,
    /// Compte-titres: dividends and gains already realised were taxed in
    /// their year; only the unrealised gain is left.
    OnlyUnrealizedLeft,
    /// No gain: nothing to tax.
    NoGain,
    /// No tax rule for this envelope.
    RulesMissing,
}

/// What happens to the latent tax when the next milestone is reached, on
/// today's gain.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MilestoneChange {
    pub years: u32,
    pub date: NaiveDate,
    /// Time left, in whole years and remaining months (0 and 0: less than a
    /// month).
    pub in_years: u32,
    pub in_months: u32,
    /// The household's latent tax would fall by this much, in euros.
    pub decrease: Decimal,
    /// This account's latent tax then.
    pub tax_after: Decimal,
}

/// The latent tax of one account. Amounts in euros, rounded to the cent.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LatentTax {
    pub regime: TaxRegime,
    /// The gain that would be taxed; negative for a loss; `None` when unknown
    /// or not computed.
    pub gain: Option<Decimal>,
    pub income_tax: Decimal,
    pub social_charges: Decimal,
    pub total: Decimal,
    /// The rates applied (the income tax one before any allowance).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub income_tax_pct: Option<Decimal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub social_charges_pct: Option<Decimal>,
    /// Assurance-vie past its milestone: the share of the household
    /// abattement given to this contract.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowance_used: Option<Decimal>,
    /// Assurance-vie past its milestone: the part of the gain at the reduced
    /// rate, 0 to 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reduced_rate_share: Option<Decimal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub milestone_reached: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_milestone: Option<MilestoneChange>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<TaxNote>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rules_effective_from: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub source_urls: Vec<String>,
}

fn pct(value: Decimal, rate_pct: Decimal) -> Decimal {
    value * rate_pct / Decimal::from(100)
}

fn milestone_date(start: NaiveDate, years: u32) -> NaiveDate {
    add_months_clamped(start, years * 12)
}

/// Whether each account is past its milestone; `None` when its type has no
/// milestone, `Some(false)` when its seniority is unknown.
fn reached(input: &TaxInput, rates: &TaxRates, today: NaiveDate) -> Option<bool> {
    let years = rates.milestone_years?;
    Some(
        input
            .seniority_start
            .is_some_and(|start| today >= milestone_date(start, years)),
    )
}

struct Context<'a> {
    inputs: &'a [TaxInput],
    rates: Vec<TaxRates>,
    household: Household,
}

/// The figures of every account, with `reached` per account.
fn compute(ctx: &Context<'_>, reached_flags: &[Option<bool>]) -> Vec<LatentTax> {
    let inputs = ctx.inputs;
    let gain_of = |i: usize| inputs[i].basis.map(|basis| inputs[i].taxable_value - basis);

    // Assurance-vie: premiums per insured person, for the reduced rate. A
    // contract without holder is the household's one person when single; in
    // a couple it is counted as its own holder, never merged with the
    // spouse's contracts under one ceiling.
    let insured = |input: &TaxInput| -> String {
        match (&input.holder_key, ctx.household) {
            (Some(holder), _) => format!("holder:{holder}"),
            (None, Household::Single) => String::new(),
            (None, Household::Couple) => format!("account:{}", input.account_id),
        }
    };
    let mut premiums: HashMap<String, Decimal> = HashMap::new();
    for input in inputs
        .iter()
        .filter(|input| input.envelope_type == EnvelopeType::AssuranceVie)
    {
        if let Some(basis) = input.basis.filter(|b| *b > Decimal::ZERO) {
            *premiums.entry(insured(input)).or_default() += basis;
        }
    }

    // Compte-titres together, and crypto-actifs together: the year's losses
    // offset its gains. The net gain of each pool is taxed, shared between
    // its accounts in gain by their gains.
    let pool_of = |envelope_type: EnvelopeType| -> Option<u8> {
        if is_crypto(envelope_type) {
            Some(0)
        } else if envelope_type == EnvelopeType::Cto {
            Some(1)
        } else {
            None
        }
    };
    let mut pool_net: HashMap<u8, Decimal> = HashMap::new();
    let mut pool_gains: HashMap<u8, Decimal> = HashMap::new();
    let mut pool_has_loss: HashMap<u8, bool> = HashMap::new();
    for (i, input) in inputs.iter().enumerate() {
        let (Some(pool), Some(gain)) = (pool_of(input.envelope_type), gain_of(i)) else {
            continue;
        };
        *pool_net.entry(pool).or_default() += gain;
        if gain > Decimal::ZERO {
            *pool_gains.entry(pool).or_default() += gain;
        } else if gain < Decimal::ZERO {
            pool_has_loss.insert(pool, true);
        }
    }
    // One abattement for the household, shared by the contracts past their
    // milestone in proportion to their gains.
    let eligible: Vec<usize> = (0..inputs.len())
        .filter(|&i| {
            inputs[i].envelope_type == EnvelopeType::AssuranceVie
                && reached_flags[i] == Some(true)
                && gain_of(i).is_some_and(|g| g > Decimal::ZERO)
        })
        .collect();
    let eligible_gain: Decimal = eligible.iter().filter_map(|&i| gain_of(i)).sum();
    let allowance_total = eligible
        .first()
        .map(|&i| ctx.rates[i].allowance(ctx.household))
        .unwrap_or(Decimal::ZERO);

    // Crypto-actifs: one exemption for the household's yearly sales.
    let crypto_sales: Decimal = inputs
        .iter()
        .filter(|input| is_crypto(input.envelope_type))
        .map(|input| input.taxable_value.max(Decimal::ZERO))
        .sum();

    (0..inputs.len())
        .map(|i| {
            let input = &inputs[i];
            let rates = &ctx.rates[i];
            let regime = TaxRegime::of(input.envelope_type);
            let mut tax = LatentTax {
                regime,
                gain: None,
                income_tax: Decimal::ZERO,
                social_charges: Decimal::ZERO,
                total: Decimal::ZERO,
                income_tax_pct: None,
                social_charges_pct: None,
                allowance_used: None,
                reduced_rate_share: None,
                milestone_reached: reached_flags[i],
                next_milestone: None,
                notes: Vec::new(),
                rules_effective_from: rates.effective_from,
                source_urls: rates.source_urls.clone(),
            };
            match regime {
                TaxRegime::AtExitNotComputed => {
                    tax.notes.push(TaxNote::AtExitNotComputed);
                    return tax;
                }
                TaxRegime::NotApplicable => return tax,
                TaxRegime::TaxedEachYear => {
                    tax.income_tax_pct = rates.income_tax_pct;
                    tax.social_charges_pct = rates.social_charges_pct;
                    tax.notes.push(TaxNote::TaxedEachYear);
                    return tax;
                }
                TaxRegime::GainOnWithdrawal | TaxRegime::UnrealizedGains => {}
            }
            let (Some(income_pct), Some(social_pct)) =
                (rates.income_tax_pct, rates.social_charges_pct)
            else {
                tax.notes.push(TaxNote::RulesMissing);
                return tax;
            };
            if rates.is_exempt() {
                tax.gain = gain_of(i);
                tax.income_tax_pct = Some(Decimal::ZERO);
                tax.social_charges_pct = Some(Decimal::ZERO);
                tax.notes.push(TaxNote::Exempt);
                return tax;
            }
            let Some(gain) = gain_of(i) else {
                tax.notes.push(TaxNote::BasisUnknown);
                return tax;
            };
            tax.gain = Some(gain.round_dp(2));
            tax.social_charges_pct = Some(social_pct);
            if input.envelope_type == EnvelopeType::Cto {
                tax.notes.push(TaxNote::OnlyUnrealizedLeft);
            }
            if is_crypto(input.envelope_type) {
                tax.notes.push(TaxNote::GlobalPortfolioGain);
            }
            if rates.milestone_years.is_some() && input.seniority_start.is_none() {
                tax.notes.push(TaxNote::SeniorityUnknown);
            }
            let after_milestone = reached_flags[i] == Some(true);
            let income_rate = if after_milestone {
                rates.income_tax_after_milestone_pct.unwrap_or(income_pct)
            } else {
                income_pct
            };
            tax.income_tax_pct = Some(income_rate);
            if matches!(
                input.envelope_type,
                EnvelopeType::Pea | EnvelopeType::PeaPme
            ) && !after_milestone
            {
                tax.notes.push(TaxNote::ClosureBeforeMilestone);
            }
            if input.envelope_type == EnvelopeType::AssuranceVie
                && input
                    .euro_fund_share
                    .is_some_and(|share| share > Decimal::ZERO)
            {
                tax.notes.push(TaxNote::FondsEurosChargedYearly);
            }
            if gain <= Decimal::ZERO {
                tax.notes.push(TaxNote::NoGain);
                return tax;
            }
            if input.envelope_type == EnvelopeType::AssuranceVie
                && input.holder_key.is_none()
                && ctx.household == Household::Couple
            {
                tax.notes.push(TaxNote::HolderUnknown);
            }
            // The part of the gain taxed: the pool's net gain shared by gains.
            let taxed_gain = match pool_of(input.envelope_type) {
                Some(pool) => {
                    let net = pool_net.get(&pool).copied().unwrap_or_default();
                    let gains = pool_gains.get(&pool).copied().unwrap_or_default();
                    if pool_has_loss.get(&pool).copied().unwrap_or(false) {
                        tax.notes.push(TaxNote::LossesOffset);
                    }
                    if gains > Decimal::ZERO {
                        net.max(Decimal::ZERO) * gain / gains
                    } else {
                        Decimal::ZERO
                    }
                }
                None => gain,
            };
            if taxed_gain <= Decimal::ZERO {
                return tax;
            }
            if is_crypto(input.envelope_type)
                && rates
                    .yearly_sales_exemption
                    .is_some_and(|limit| crypto_sales <= limit)
            {
                tax.notes.push(TaxNote::WithinSalesExemption);
                return tax;
            }

            let income_tax = if input.envelope_type == EnvelopeType::AssuranceVie && after_milestone
            {
                // The reduced rate on the gain of premiums up to the ceiling,
                // the income tax rate beyond; the abattement comes off the
                // reduced-rate part first.
                let share = match (
                    rates.reduced_rate_premiums_ceiling,
                    premiums.get(&insured(input)),
                ) {
                    (Some(ceiling), Some(total)) if *total > ceiling => ceiling / *total,
                    _ => Decimal::ONE,
                };
                if share < Decimal::ONE {
                    tax.notes.push(TaxNote::PremiumsAboveReducedCeiling);
                }
                let allowance = if eligible_gain > Decimal::ZERO {
                    (allowance_total * gain / eligible_gain).min(gain)
                } else {
                    Decimal::ZERO
                };
                if eligible.len() > 1 && allowance > Decimal::ZERO {
                    tax.notes.push(TaxNote::AllowanceShared);
                }
                tax.allowance_used = Some(allowance.round_dp(2));
                tax.reduced_rate_share = Some(share.round_dp(4));
                let reduced_part = gain * share;
                let full_part = gain - reduced_part;
                let reduced_left = (reduced_part - allowance).max(Decimal::ZERO);
                let allowance_left = (allowance - reduced_part).max(Decimal::ZERO);
                let full_left = (full_part - allowance_left).max(Decimal::ZERO);
                pct(reduced_left, income_rate) + pct(full_left, income_pct)
            } else {
                pct(taxed_gain, income_rate)
            };
            // Assurance-vie: the fonds euros' share of the gain already bore
            // its prélèvements sociaux, year by year.
            let social_base = match input.euro_fund_share {
                Some(share) if input.envelope_type == EnvelopeType::AssuranceVie => {
                    taxed_gain * (Decimal::ONE - share.clamp(Decimal::ZERO, Decimal::ONE))
                }
                _ => taxed_gain,
            };
            tax.income_tax = income_tax.round_dp(2);
            tax.social_charges = pct(social_base, social_pct).round_dp(2);
            tax.total = tax.income_tax + tax.social_charges;
            tax
        })
        .collect()
}

fn is_crypto(envelope_type: EnvelopeType) -> bool {
    matches!(
        envelope_type,
        EnvelopeType::CryptoWallet | EnvelopeType::CryptoPlatform
    )
}

/// The latent tax of each account (same order as `inputs`), with what the
/// next milestone would change for the household.
pub fn estimate_latent_taxes(
    inputs: &[TaxInput],
    rules: &[EnvelopeRule],
    household: Household,
    today: NaiveDate,
) -> Vec<LatentTax> {
    let ctx = Context {
        inputs,
        rates: inputs
            .iter()
            .map(|input| TaxRates::in_force(rules, input.envelope_type, today))
            .collect(),
        household,
    };
    let flags: Vec<Option<bool>> = inputs
        .iter()
        .zip(&ctx.rates)
        .map(|(input, rates)| reached(input, rates, today))
        .collect();
    let mut taxes = compute(&ctx, &flags);
    let total_now: Decimal = taxes.iter().map(|tax| tax.total).sum();

    for i in 0..inputs.len() {
        let (Some(false), Some(start), Some(years)) = (
            flags[i],
            inputs[i].seniority_start,
            ctx.rates[i].milestone_years,
        ) else {
            continue;
        };
        if taxes[i].gain.is_none() {
            continue;
        }
        let date = milestone_date(start, years);
        let mut flipped = flags.clone();
        flipped[i] = Some(true);
        let after = compute(&ctx, &flipped);
        let total_after: Decimal = after.iter().map(|tax| tax.total).sum();
        let months = whole_months_between(today, date);
        taxes[i].next_milestone = Some(MilestoneChange {
            years,
            date,
            in_years: months / 12,
            in_months: months % 12,
            decrease: (total_now - total_after).max(Decimal::ZERO),
            tax_after: after[i].total,
        });
    }
    taxes
}
