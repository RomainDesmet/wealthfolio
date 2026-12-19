//! French savings envelopes (enveloppes) : the envelope of each account, its
//! fees, and the dated rules (« règles de l'année ») its ceilings come from.
//!
//! What is stored is facts the user confirms: the envelope type, the opening
//! date, the fees. Everything derived from them (seniority, how full a
//! ceiling is) is computed on read from the activities and valuations the app
//! already has, so the later tax, fee, alert and report features read the
//! same facts and the same rules.

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::errors::{Error, Result, ValidationError};

/// The currency every rule amount is expressed in.
pub const RULES_CURRENCY: &str = "EUR";

/// The French envelope an account is held in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EnvelopeType {
    /// Plan d'épargne en actions.
    Pea,
    /// PEA « PME-ETI ».
    PeaPme,
    /// Contrat d'assurance-vie.
    AssuranceVie,
    /// Plan d'épargne retraite individuel.
    Per,
    /// Compte-titres ordinaire.
    Cto,
    LivretA,
    /// Livret de développement durable et solidaire.
    Ldds,
    /// Livret d'épargne populaire.
    Lep,
    LivretJeune,
    /// Compte épargne logement.
    Cel,
    /// Plan épargne logement.
    Pel,
    CompteCourant,
    CompteATerme,
    /// Crypto-actifs held in a wallet of one's own.
    CryptoWallet,
    /// Crypto-actifs held on a platform (exchange).
    CryptoPlatform,
    Other,
}

impl EnvelopeType {
    /// Every type, in the order the app lists them.
    pub const ALL: &'static [EnvelopeType] = &[
        EnvelopeType::Pea,
        EnvelopeType::PeaPme,
        EnvelopeType::AssuranceVie,
        EnvelopeType::Per,
        EnvelopeType::Cto,
        EnvelopeType::LivretA,
        EnvelopeType::Ldds,
        EnvelopeType::Lep,
        EnvelopeType::LivretJeune,
        EnvelopeType::Cel,
        EnvelopeType::Pel,
        EnvelopeType::CompteCourant,
        EnvelopeType::CompteATerme,
        EnvelopeType::CryptoWallet,
        EnvelopeType::CryptoPlatform,
        EnvelopeType::Other,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            EnvelopeType::Pea => "PEA",
            EnvelopeType::PeaPme => "PEA_PME",
            EnvelopeType::AssuranceVie => "ASSURANCE_VIE",
            EnvelopeType::Per => "PER",
            EnvelopeType::Cto => "CTO",
            EnvelopeType::LivretA => "LIVRET_A",
            EnvelopeType::Ldds => "LDDS",
            EnvelopeType::Lep => "LEP",
            EnvelopeType::LivretJeune => "LIVRET_JEUNE",
            EnvelopeType::Cel => "CEL",
            EnvelopeType::Pel => "PEL",
            EnvelopeType::CompteCourant => "COMPTE_COURANT",
            EnvelopeType::CompteATerme => "COMPTE_A_TERME",
            EnvelopeType::CryptoWallet => "CRYPTO_WALLET",
            EnvelopeType::CryptoPlatform => "CRYPTO_PLATFORM",
            EnvelopeType::Other => "OTHER",
        }
    }

    pub fn from_code(value: &str) -> Result<Self> {
        let code = value.trim().to_ascii_uppercase();
        Self::ALL
            .iter()
            .copied()
            .find(|kind| kind.as_str() == code)
            .ok_or_else(|| {
                Error::Validation(ValidationError::InvalidInput(format!(
                    "Unknown envelope type '{code}'"
                )))
            })
    }

    /// Whether a later versement date can start the envelope's fiscal
    /// seniority instead of its opening date (assurance-vie: the date of the
    /// first versement).
    pub fn uses_first_deposit_date(self) -> bool {
        matches!(self, EnvelopeType::AssuranceVie)
    }
}

impl std::fmt::Display for EnvelopeType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Fees of the envelope itself (not of the funds held in it). Rates are in
/// percent (`0.6` means 0.6 %), amounts in the account's currency. Every fee
/// is optional: unknown is not zero.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvelopeFees {
    /// Frais de gestion, % per year of the amount held (e.g. unités de compte).
    #[serde(default)]
    pub management_fee_pct: Option<Decimal>,
    /// Frais sur versement, % of each versement.
    #[serde(default)]
    pub deposit_fee_pct: Option<Decimal>,
    /// Droits de garde, % per year of the amount held.
    #[serde(default)]
    pub custody_fee_pct: Option<Decimal>,
    /// Droits de garde, fixed amount per year.
    #[serde(default)]
    pub custody_fee_amount: Option<Decimal>,
    /// Frais d'arbitrage, % of the amount moved.
    #[serde(default)]
    pub arbitration_fee_pct: Option<Decimal>,
    /// Frais d'arbitrage, fixed amount per arbitrage.
    #[serde(default)]
    pub arbitration_fee_amount: Option<Decimal>,
}

impl EnvelopeFees {
    pub fn is_empty(&self) -> bool {
        self == &EnvelopeFees::default()
    }

    fn validate(&self) -> Result<()> {
        let rates = [
            ("managementFeePct", self.management_fee_pct),
            ("depositFeePct", self.deposit_fee_pct),
            ("custodyFeePct", self.custody_fee_pct),
            ("arbitrationFeePct", self.arbitration_fee_pct),
        ];
        for (name, value) in rates {
            if let Some(value) = value {
                if value < Decimal::ZERO || value > Decimal::from(100) {
                    return Err(invalid(format!("{name} must be between 0 and 100 (%)")));
                }
            }
        }
        let amounts = [
            ("custodyFeeAmount", self.custody_fee_amount),
            ("arbitrationFeeAmount", self.arbitration_fee_amount),
        ];
        for (name, value) in amounts {
            if value.is_some_and(|value| value < Decimal::ZERO) {
                return Err(invalid(format!("{name} cannot be negative")));
            }
        }
        Ok(())
    }
}

/// Versements made before the history the app holds (history imported late,
/// a plan transferred from another bank): the cumulative amount known on a
/// date. Activities after that date are added to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DepositsBaseline {
    /// Cumulative versements up to and including `as_of`, in euros.
    pub amount: Decimal,
    pub as_of: NaiveDate,
}

/// The facts the user confirms about an account's envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvelopeFacts {
    pub envelope_type: EnvelopeType,
    /// Date d'ouverture. Unknown when `None`.
    #[serde(default)]
    pub opening_date: Option<NaiveDate>,
    /// Assurance-vie: the date of the first versement when it differs from
    /// the opening date; it starts the 8-year seniority.
    #[serde(default)]
    pub first_deposit_date: Option<NaiveDate>,
    /// Titulaire. Ceilings that are per person (PEA and PEA-PME together) are
    /// shared between the accounts of the same holder; blank is one holder.
    #[serde(default)]
    pub holder: Option<String>,
    #[serde(default)]
    pub fees: EnvelopeFees,
    #[serde(default)]
    pub deposits_baseline: Option<DepositsBaseline>,
}

impl EnvelopeFacts {
    pub fn new(envelope_type: EnvelopeType) -> Self {
        Self {
            envelope_type,
            opening_date: None,
            first_deposit_date: None,
            holder: None,
            fees: EnvelopeFees::default(),
            deposits_baseline: None,
        }
    }

    /// The facts as they are stored: holder trimmed (blank is none), a first
    /// versement date only where the type uses one.
    pub fn normalized(mut self) -> Self {
        self.holder = self
            .holder
            .as_deref()
            .map(str::trim)
            .filter(|holder| !holder.is_empty())
            .map(str::to_string);
        if !self.envelope_type.uses_first_deposit_date() {
            self.first_deposit_date = None;
        }
        self
    }

    pub fn validate(&self, today: NaiveDate) -> Result<()> {
        if let Some(opening) = self.opening_date {
            if opening > today {
                return Err(invalid("openingDate cannot be in the future".to_string()));
            }
        }
        if let Some(first) = self.first_deposit_date {
            if first > today {
                return Err(invalid(
                    "firstDepositDate cannot be in the future".to_string(),
                ));
            }
            if self.opening_date.is_some_and(|opening| first < opening) {
                return Err(invalid(
                    "firstDepositDate cannot be before openingDate".to_string(),
                ));
            }
        }
        if self
            .holder
            .as_deref()
            .is_some_and(|holder| holder.chars().count() > 60)
        {
            return Err(invalid("holder is at most 60 characters".to_string()));
        }
        if let Some(baseline) = &self.deposits_baseline {
            if baseline.amount < Decimal::ZERO {
                return Err(invalid(
                    "depositsBaseline.amount cannot be negative".to_string(),
                ));
            }
            if baseline.as_of > today {
                return Err(invalid(
                    "depositsBaseline.asOf cannot be in the future".to_string(),
                ));
            }
            if self
                .opening_date
                .is_some_and(|opening| baseline.as_of < opening)
            {
                return Err(invalid(
                    "depositsBaseline.asOf cannot be before openingDate".to_string(),
                ));
            }
        }
        self.fees.validate()
    }

    /// The date the envelope's fiscal seniority starts from.
    pub fn seniority_start(&self) -> Option<NaiveDate> {
        if self.envelope_type.uses_first_deposit_date() {
            self.first_deposit_date.or(self.opening_date)
        } else {
            self.opening_date
        }
    }
}

/// An account's stored envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountEnvelope {
    pub account_id: String,
    #[serde(flatten)]
    pub facts: EnvelopeFacts,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

/// What a dated rule sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EnvelopeRuleKind {
    /// Plafond on cumulative versements since opening (PEA, PEL). Retraits do
    /// not give room back.
    DepositCeiling,
    /// Plafond on versements of this envelope and of the holder's PEA together
    /// (PEA-PME).
    CombinedDepositCeiling,
    /// Plafond on the balance (livrets, CEL). Capitalised interest can take
    /// the balance above it.
    BalanceCeiling,
    /// Years of seniority after which the envelope's tax treatment changes
    /// (PEA 5 years, assurance-vie 8 years).
    MilestoneYears,
    /// Impôt sur le revenu on gains (the 12,8 % of the prélèvement forfaitaire
    /// unique), in percent; before the milestone when the type has one.
    IncomeTaxPct,
    /// Prélèvements sociaux on gains, in percent.
    SocialChargesPct,
    /// Impôt sur le revenu once the milestone is reached (PEA 0 %,
    /// assurance-vie 7,5 %), in percent.
    IncomeTaxAfterMilestonePct,
    /// Assurance-vie after the milestone: yearly abattement of a single
    /// person's household, in euros.
    YearlyAllowanceSingle,
    /// Assurance-vie after the milestone: yearly abattement of a couple taxed
    /// jointly, in euros.
    YearlyAllowanceCouple,
    /// Assurance-vie after the milestone: premiums (per insured person) whose
    /// gains take the reduced rate; beyond, the income tax rate applies.
    ReducedRatePremiumsCeiling,
    /// Crypto-actifs: total yearly sale prices of the household up to which
    /// sales are exempt, in euros.
    YearlySalesExemption,
}

impl EnvelopeRuleKind {
    pub const ALL: &'static [EnvelopeRuleKind] = &[
        EnvelopeRuleKind::DepositCeiling,
        EnvelopeRuleKind::CombinedDepositCeiling,
        EnvelopeRuleKind::BalanceCeiling,
        EnvelopeRuleKind::MilestoneYears,
        EnvelopeRuleKind::IncomeTaxPct,
        EnvelopeRuleKind::SocialChargesPct,
        EnvelopeRuleKind::IncomeTaxAfterMilestonePct,
        EnvelopeRuleKind::YearlyAllowanceSingle,
        EnvelopeRuleKind::YearlyAllowanceCouple,
        EnvelopeRuleKind::ReducedRatePremiumsCeiling,
        EnvelopeRuleKind::YearlySalesExemption,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            EnvelopeRuleKind::DepositCeiling => "DEPOSIT_CEILING",
            EnvelopeRuleKind::CombinedDepositCeiling => "COMBINED_DEPOSIT_CEILING",
            EnvelopeRuleKind::BalanceCeiling => "BALANCE_CEILING",
            EnvelopeRuleKind::MilestoneYears => "MILESTONE_YEARS",
            EnvelopeRuleKind::IncomeTaxPct => "INCOME_TAX_PCT",
            EnvelopeRuleKind::SocialChargesPct => "SOCIAL_CHARGES_PCT",
            EnvelopeRuleKind::IncomeTaxAfterMilestonePct => "INCOME_TAX_AFTER_MILESTONE_PCT",
            EnvelopeRuleKind::YearlyAllowanceSingle => "YEARLY_ALLOWANCE_SINGLE",
            EnvelopeRuleKind::YearlyAllowanceCouple => "YEARLY_ALLOWANCE_COUPLE",
            EnvelopeRuleKind::ReducedRatePremiumsCeiling => "REDUCED_RATE_PREMIUMS_CEILING",
            EnvelopeRuleKind::YearlySalesExemption => "YEARLY_SALES_EXEMPTION",
        }
    }

    pub fn from_code(value: &str) -> Result<Self> {
        let code = value.trim().to_ascii_uppercase();
        Self::ALL
            .iter()
            .copied()
            .find(|kind| kind.as_str() == code)
            .ok_or_else(|| invalid(format!("Unknown envelope rule kind '{code}'")))
    }

    pub fn is_ceiling(self) -> bool {
        matches!(
            self,
            EnvelopeRuleKind::DepositCeiling
                | EnvelopeRuleKind::CombinedDepositCeiling
                | EnvelopeRuleKind::BalanceCeiling
        )
    }

    /// A rate in percent, which may be 0 (an exemption).
    pub fn is_percent(self) -> bool {
        matches!(
            self,
            EnvelopeRuleKind::IncomeTaxPct
                | EnvelopeRuleKind::SocialChargesPct
                | EnvelopeRuleKind::IncomeTaxAfterMilestonePct
        )
    }

    /// The rule kinds an envelope type takes: at most one ceiling, so a fill
    /// never has to pick between two. The PEA's share of the PEA + PEA-PME
    /// ceiling is the PEA-PME's combined rule. The tax rules are those the
    /// latent tax reads; a PER has none (taxed at exit, by choices made at each
    /// versement), a current account or an « other » envelope neither.
    pub fn allowed_for(envelope_type: EnvelopeType) -> &'static [EnvelopeRuleKind] {
        use EnvelopeRuleKind::*;
        match envelope_type {
            EnvelopeType::Pea => &[
                DepositCeiling,
                MilestoneYears,
                IncomeTaxPct,
                SocialChargesPct,
                IncomeTaxAfterMilestonePct,
            ],
            EnvelopeType::PeaPme => &[
                CombinedDepositCeiling,
                MilestoneYears,
                IncomeTaxPct,
                SocialChargesPct,
                IncomeTaxAfterMilestonePct,
            ],
            EnvelopeType::AssuranceVie => &[
                MilestoneYears,
                IncomeTaxPct,
                SocialChargesPct,
                IncomeTaxAfterMilestonePct,
                YearlyAllowanceSingle,
                YearlyAllowanceCouple,
                ReducedRatePremiumsCeiling,
            ],
            EnvelopeType::Pel => &[DepositCeiling, IncomeTaxPct, SocialChargesPct],
            EnvelopeType::LivretA
            | EnvelopeType::Ldds
            | EnvelopeType::Lep
            | EnvelopeType::LivretJeune
            | EnvelopeType::Cel => &[BalanceCeiling, IncomeTaxPct, SocialChargesPct],
            EnvelopeType::Cto | EnvelopeType::CompteATerme => &[IncomeTaxPct, SocialChargesPct],
            EnvelopeType::CryptoWallet | EnvelopeType::CryptoPlatform => {
                &[IncomeTaxPct, SocialChargesPct, YearlySalesExemption]
            }
            EnvelopeType::Per | EnvelopeType::CompteCourant | EnvelopeType::Other => &[],
        }
    }
}

/// One dated rule: from `effective_from` on, `envelope_type` has `kind` set to
/// `value` (euros for a ceiling, an allowance or a threshold, years for a
/// milestone, percent for a tax rate), until a rule of the same type and kind
/// with a later date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvelopeRule {
    pub envelope_type: EnvelopeType,
    pub kind: EnvelopeRuleKind,
    pub value: Decimal,
    pub effective_from: NaiveDate,
    /// The official page the figure was checked on.
    #[serde(default)]
    pub source_url: Option<String>,
}

impl EnvelopeRule {
    pub fn validate(&self) -> Result<()> {
        if !EnvelopeRuleKind::allowed_for(self.envelope_type).contains(&self.kind) {
            return Err(invalid(format!(
                "{} does not take a {} rule",
                self.envelope_type,
                self.kind.as_str()
            )));
        }
        if self.kind.is_percent() {
            if self.value < Decimal::ZERO || self.value > Decimal::from(100) {
                return Err(invalid(format!(
                    "{} {} must be between 0 and 100 (%)",
                    self.envelope_type,
                    self.kind.as_str()
                )));
            }
        } else if self.value <= Decimal::ZERO {
            return Err(invalid(format!(
                "{} {} must be greater than 0",
                self.envelope_type,
                self.kind.as_str()
            )));
        }
        if self.kind == EnvelopeRuleKind::MilestoneYears
            && (self.value.fract() != Decimal::ZERO || self.value > Decimal::from(99))
        {
            return Err(invalid(format!(
                "{} MILESTONE_YEARS must be a whole number of years",
                self.envelope_type
            )));
        }
        if let Some(url) = &self.source_url {
            if !(url.starts_with("https://") || url.starts_with("http://")) {
                return Err(invalid("sourceUrl must be an http(s) link".to_string()));
            }
        }
        Ok(())
    }
}

/// The rules of one date, replaced as a whole when the user saves them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvelopeRuleSet {
    pub effective_from: NaiveDate,
    pub rules: Vec<EnvelopeRuleInput>,
}

/// A rule inside a [`EnvelopeRuleSet`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvelopeRuleInput {
    pub envelope_type: EnvelopeType,
    pub kind: EnvelopeRuleKind,
    pub value: Decimal,
    #[serde(default)]
    pub source_url: Option<String>,
}

/// The rules in force on `date` for `envelope_type`: for each kind, the rule
/// with the latest `effective_from` on or before `date`. Before the first
/// dated rule of a kind, the earliest one applies, so an old opening date
/// still finds a figure.
pub fn rules_in_force(
    rules: &[EnvelopeRule],
    envelope_type: EnvelopeType,
    date: NaiveDate,
) -> Vec<EnvelopeRule> {
    EnvelopeRuleKind::ALL
        .iter()
        .filter_map(|kind| {
            let candidates = rules
                .iter()
                .filter(|rule| rule.envelope_type == envelope_type && rule.kind == *kind);
            candidates
                .clone()
                .filter(|rule| rule.effective_from <= date)
                .max_by_key(|rule| rule.effective_from)
                .or_else(|| candidates.min_by_key(|rule| rule.effective_from))
                .cloned()
        })
        .collect()
}

/// Seniority (ancienneté) of an envelope on a date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Seniority {
    /// The date seniority counts from (opening date, or the first versement
    /// date of an assurance-vie).
    pub since: NaiveDate,
    /// Whole years and remaining whole months elapsed.
    pub years: u32,
    pub months: u32,
    /// The milestone of the rules in force, when the type has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub milestone: Option<SeniorityMilestone>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeniorityMilestone {
    pub years: u32,
    /// The day the milestone is reached.
    pub date: NaiveDate,
    pub reached: bool,
}

/// How a ceiling's use is measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CeilingBasis {
    /// Cumulative versements.
    Deposits,
    /// The latest balance.
    Balance,
}

/// Why a ceiling's fill is partial or missing. Informative only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CeilingNote {
    /// No opening date: every versement the app holds is counted.
    OpeningDateUnknown,
    /// No versement recorded for the account (nor a baseline).
    NoDepositsRecorded,
    /// The account tracks holdings, not activities: versements are unknown
    /// unless a baseline is entered.
    HoldingsTracked,
    /// No valuation yet for a balance ceiling.
    NoValuation,
    /// Capitalised interest can take the balance above the ceiling.
    InterestCanExceed,
    /// A versement could not be converted to euros and was left out.
    ConversionMissing,
    /// A PEA: the PEA + PEA-PME ceiling of its holder leaves less room than
    /// the PEA's own ceiling; `remaining` is that smaller room.
    SharedCeilingLimits,
    /// An account sharing the PEA + PEA-PME ceiling cannot be measured, so
    /// the shared room is unknown.
    SharedCeilingUnmeasured,
    /// Several PEA or PEA-PME with the same holder (or one with a holder and
    /// one without): who shares the combined ceiling needs the holder.
    HolderNeeded,
}

/// How full an envelope's ceiling is. Amounts in euros.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CeilingFill {
    pub kind: EnvelopeRuleKind,
    pub basis: CeilingBasis,
    pub ceiling: Decimal,
    pub currency: String,
    /// What counts against the ceiling; `None` when it cannot be measured.
    pub used: Option<Decimal>,
    /// Room left, never below zero: `ceiling - used`, or for a PEA the
    /// smaller room of its own and of its holder's PEA + PEA-PME ceiling.
    pub remaining: Option<Decimal>,
    /// A balance ceiling: the day of the balance read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valued_on: Option<NaiveDate>,
    /// A PEA with its holder's PEA-PME: the PEA + PEA-PME ceiling and the
    /// versements of both counted against it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shared_ceiling: Option<SharedCeiling>,
    /// The holder's other accounts under the PEA + PEA-PME ceiling: the PEA
    /// of a PEA-PME, or the PEA-PME of a PEA whose room it limits.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shared_with_account_ids: Vec<String>,
    /// First day of versements counted (the opening date, or the day after
    /// the baseline).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counted_from: Option<NaiveDate>,
    /// Number of versement activities counted.
    pub deposit_count: usize,
    /// Baseline amount included in `used`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub baseline_amount: Option<Decimal>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<CeilingNote>,
    pub rule_effective_from: NaiveDate,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule_source_url: Option<String>,
}

/// The PEA + PEA-PME ceiling seen from the PEA. Amounts in euros.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedCeiling {
    pub ceiling: Decimal,
    pub used: Decimal,
}

/// How sure an envelope suggestion is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SuggestionConfidence {
    /// The account name names the envelope.
    Name,
    /// Only the account type hints at it.
    AccountType,
}

/// A best guess for an account without an envelope, shown for the user to
/// confirm. Never stored on its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvelopeSuggestion {
    pub envelope_type: EnvelopeType,
    pub confidence: SuggestionConfidence,
}

/// The account fields the envelope views show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvelopeAccountSummary {
    pub id: String,
    pub name: String,
    pub account_type: String,
    pub currency: String,
    pub group: Option<String>,
    pub is_active: bool,
}

/// Everything the app knows about one account's envelope.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountEnvelopeOverview {
    pub account: EnvelopeAccountSummary,
    pub envelope: Option<AccountEnvelope>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<EnvelopeSuggestion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seniority: Option<Seniority>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<CeilingFill>,
}

/// A cash movement that may be a versement, as read for ceilings.
#[derive(Debug, Clone)]
pub struct EnvelopeFlowActivity {
    pub id: String,
    pub account_id: String,
    pub activity_type: String,
    pub activity_instant: DateTime<Utc>,
    /// Final amount (absolute), fees and taxes added back.
    pub amount: Option<Decimal>,
    pub currency: String,
    pub metadata: Option<String>,
    pub source_group_id: Option<String>,
}

fn invalid(message: String) -> Error {
    Error::Validation(ValidationError::InvalidInput(message))
}
