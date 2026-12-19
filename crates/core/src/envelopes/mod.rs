//! Envelopes (enveloppes) - the French envelope of each account, its fees,
//! its seniority and how full its ceiling is, from dated rules; its latent
//! tax and what its fees cost (« Fiscalité et frais »).

mod envelopes_compute;
mod envelopes_fees;
mod envelopes_fiscal;
mod envelopes_fiscal_provider;
mod envelopes_fiscal_service;
mod envelopes_fiscal_traits;
mod envelopes_model;
mod envelopes_overview;
mod envelopes_service;
mod envelopes_tax;
mod envelopes_traits;

pub use envelopes_compute::{
    add_months_clamped, pro_rata_basis, remaining, seniority, suggest_envelope, versements,
    whole_months_between, BasisDay,
};
pub use envelopes_fees::{
    estimate_fees, project, ChargesSource, FeeEstimate, FeeInput, FeeNote, FeeProjection,
    FundPosition, DEFAULT_ASSUMED_RETURN_PCT, PROJECTION_YEARS,
};
pub use envelopes_fiscal::{
    build_fiscal_overview, AccountFiscal, AccountFiscalData, AssetOngoingCharges, FeeLine,
    FiscalInputs, FiscalNote, FiscalOverview, FiscalSettings, FiscalTotals, FEE_LINES,
};
pub use envelopes_fiscal_provider::{
    needs_provider_charges, provider_queue, read_provider_queue, with_provider_charges,
    ProviderAnswer, ProviderChargesRead, ProviderReadBudget, PROVIDER_RECHECK_DAYS,
    PROVIDER_RETRY_DAYS,
};
pub use envelopes_fiscal_service::provider_ongoing_charges_pct;
pub use envelopes_fiscal_traits::{EnvelopeFiscalRepositoryTrait, EnvelopeFiscalSources};
pub use envelopes_model::{
    rules_in_force, AccountEnvelope, AccountEnvelopeOverview, CeilingBasis, CeilingFill,
    CeilingNote, DepositsBaseline, EnvelopeAccountSummary, EnvelopeFacts, EnvelopeFees,
    EnvelopeFlowActivity, EnvelopeRule, EnvelopeRuleInput, EnvelopeRuleKind, EnvelopeRuleSet,
    EnvelopeSuggestion, EnvelopeType, Seniority, SeniorityMilestone, SharedCeiling,
    SuggestionConfidence, RULES_CURRENCY,
};
pub use envelopes_overview::{
    build_overviews, can_hold_envelope, needed_data, Balance, NeededData, OverviewInputs, ToEuros,
};
pub use envelopes_service::{validate_rule_set, EnvelopeService};
pub use envelopes_tax::{
    estimate_latent_taxes, Household, LatentTax, MilestoneChange, TaxInput, TaxNote, TaxRates,
    TaxRegime,
};
pub use envelopes_traits::{
    EnvelopeActivityReaderTrait, EnvelopeRepositoryTrait, EnvelopeServiceTrait,
};

#[cfg(test)]
mod envelopes_fiscal_tests;
#[cfg(test)]
mod envelopes_tests;
