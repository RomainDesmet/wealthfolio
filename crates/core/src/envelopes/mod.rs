//! Envelopes (enveloppes) - the French envelope of each account, its fees,
//! its seniority and how full its ceiling is, from dated rules.

mod envelopes_compute;
mod envelopes_model;
mod envelopes_overview;
mod envelopes_service;
mod envelopes_traits;

pub use envelopes_compute::{
    add_months_clamped, remaining, seniority, suggest_envelope, versements, whole_months_between,
};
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
pub use envelopes_traits::{
    EnvelopeActivityReaderTrait, EnvelopeRepositoryTrait, EnvelopeServiceTrait,
};

#[cfg(test)]
mod envelopes_tests;
