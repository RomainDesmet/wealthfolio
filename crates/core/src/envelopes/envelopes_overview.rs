//! Assembles account envelope overviews from data already read: accounts,
//! envelopes, rules, versement activities and latest balances. Pure, so the
//! ceilings are tested without a database.

use std::collections::HashMap;

use chrono::NaiveDate;
use chrono_tz::Tz;
use rust_decimal::Decimal;

use super::envelopes_compute::{remaining, seniority, suggest_envelope, versements};
use super::envelopes_model::{
    rules_in_force, AccountEnvelope, AccountEnvelopeOverview, CeilingBasis, CeilingFill,
    CeilingNote, EnvelopeAccountSummary, EnvelopeFacts, EnvelopeFlowActivity, EnvelopeRule,
    EnvelopeRuleKind, EnvelopeType, SharedCeiling, RULES_CURRENCY,
};
use crate::accounts::{account_types, Account, TrackingMode};
use crate::utils::time_utils::activity_date_in_tz;

/// Converts an amount to euros, on a date (versements) or at the latest rate
/// (balances). `None` when no rate is known.
pub type ToEuros<'a> = dyn Fn(Decimal, &str, Option<NaiveDate>) -> Option<Decimal> + 'a;

/// Whether an account can hold an envelope.
pub fn can_hold_envelope(account: &Account) -> bool {
    !account.is_archived && account.account_type != account_types::CREDIT_CARD
}

/// What an overview reads besides activities and balances.
pub struct OverviewInputs<'a> {
    /// Every account that can hold an envelope.
    pub accounts: &'a [Account],
    pub envelopes: &'a [AccountEnvelope],
    pub rules: &'a [EnvelopeRule],
    pub today: NaiveDate,
    pub tz: Tz,
}

/// The accounts whose versements, and those whose balance, the overviews of
/// `only` (or of every account) need.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct NeededData {
    pub deposit_account_ids: Vec<String>,
    pub balance_account_ids: Vec<String>,
}

fn holder_key(facts: &EnvelopeFacts) -> Option<String> {
    facts
        .holder
        .as_deref()
        .map(|holder| holder.trim().to_lowercase())
        .filter(|holder| !holder.is_empty())
}

/// Two envelopes may belong to the same person: same holder, or a holder
/// missing on either side.
fn may_share_holder(a: &EnvelopeFacts, b: &EnvelopeFacts) -> bool {
    match (holder_key(a), holder_key(b)) {
        (Some(a), Some(b)) => a == b,
        _ => true,
    }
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

/// Who shares the PEA + PEA-PME ceiling with a PEA or a PEA-PME.
#[derive(Debug, Clone, PartialEq, Eq)]
enum CeilingPartner {
    /// Not a PEA nor a PEA-PME, or no account of the other kind.
    Alone,
    /// The holder's PEA-PME (for a PEA) or PEA (for a PEA-PME).
    Shared(String),
    /// Several accounts could be the partner (two PEA under one holder, or a
    /// holder missing): the holder decides, so nothing is shared.
    HolderNeeded,
}

/// The PEA-PME of a PEA, the PEA of a PEA-PME.
fn other_half(envelope_type: EnvelopeType) -> Option<EnvelopeType> {
    match envelope_type {
        EnvelopeType::Pea => Some(EnvelopeType::PeaPme),
        EnvelopeType::PeaPme => Some(EnvelopeType::Pea),
        _ => None,
    }
}

/// The one account of the other half that may share `envelope`'s holder,
/// when no other account of its own half may also.
fn sole_candidate<'a>(
    inputs: &OverviewInputs<'a>,
    envelope: &AccountEnvelope,
) -> Option<&'a AccountEnvelope> {
    let own_type = envelope.facts.envelope_type;
    let other_type = other_half(own_type)?;
    let candidates = inputs.envelopes.iter().filter(|other| {
        other.account_id != envelope.account_id
            && inputs.accounts.iter().any(|a| a.id == other.account_id)
            && may_share_holder(&other.facts, &envelope.facts)
    });
    let mut partner = None;
    for other in candidates {
        if other.facts.envelope_type == own_type {
            return None;
        }
        if other.facts.envelope_type == other_type {
            if partner.is_some() {
                return None;
            }
            partner = Some(other);
        }
    }
    partner
}

/// One PEA and one PEA-PME share the ceiling only when each is the other's
/// sole candidate: a guess on either side would count someone else's
/// versements.
fn ceiling_partner(inputs: &OverviewInputs<'_>, envelope: &AccountEnvelope) -> CeilingPartner {
    let Some(other_type) = other_half(envelope.facts.envelope_type) else {
        return CeilingPartner::Alone;
    };
    if let Some(partner) = sole_candidate(inputs, envelope) {
        if sole_candidate(inputs, partner)
            .is_some_and(|back| back.account_id == envelope.account_id)
        {
            return CeilingPartner::Shared(partner.account_id.clone());
        }
    }
    let any_candidate = inputs.envelopes.iter().any(|other| {
        other.facts.envelope_type == other_type
            && inputs.accounts.iter().any(|a| a.id == other.account_id)
            && may_share_holder(&other.facts, &envelope.facts)
    });
    if any_candidate {
        CeilingPartner::HolderNeeded
    } else {
        CeilingPartner::Alone
    }
}

/// The PEA + PEA-PME ceiling in force, from the PEA-PME's rules.
fn combined_rule(inputs: &OverviewInputs<'_>) -> Option<EnvelopeRule> {
    rules_in_force(inputs.rules, EnvelopeType::PeaPme, inputs.today)
        .into_iter()
        .find(|rule| rule.kind == EnvelopeRuleKind::CombinedDepositCeiling)
}

fn wanted<'a>(inputs: &OverviewInputs<'a>, only: Option<&str>) -> Vec<&'a Account> {
    inputs
        .accounts
        .iter()
        .filter(|account| only.is_none_or(|id| account.id == id))
        .collect()
}

fn envelope_of<'a>(inputs: &OverviewInputs<'a>, account_id: &str) -> Option<&'a AccountEnvelope> {
    inputs
        .envelopes
        .iter()
        .find(|envelope| envelope.account_id == account_id)
}

pub fn needed_data(inputs: &OverviewInputs<'_>, only: Option<&str>) -> NeededData {
    let mut needed = NeededData::default();
    for account in wanted(inputs, only) {
        let Some(envelope) = envelope_of(inputs, &account.id) else {
            continue;
        };
        for rule in rules_in_force(inputs.rules, envelope.facts.envelope_type, inputs.today) {
            match rule.kind {
                EnvelopeRuleKind::DepositCeiling | EnvelopeRuleKind::CombinedDepositCeiling => {
                    needed.deposit_account_ids.push(account.id.clone());
                    if let CeilingPartner::Shared(partner) = ceiling_partner(inputs, envelope) {
                        needed.deposit_account_ids.push(partner);
                    }
                }
                EnvelopeRuleKind::BalanceCeiling => {
                    needed.balance_account_ids.push(account.id.clone())
                }
                // Seniority and tax rules read no activity nor balance here.
                _ => {}
            }
        }
    }
    needed.deposit_account_ids.sort();
    needed.deposit_account_ids.dedup();
    needed.balance_account_ids.sort();
    needed.balance_account_ids.dedup();
    needed
}

/// Versements counted for one account.
#[derive(Debug, Clone, Default)]
struct DepositTally {
    used: Option<Decimal>,
    count: usize,
    counted_from: Option<NaiveDate>,
    baseline: Option<Decimal>,
    notes: Vec<CeilingNote>,
}

fn tally_deposits(
    account: &Account,
    facts: &EnvelopeFacts,
    activities: &[EnvelopeFlowActivity],
    tz: Tz,
    to_euros: &ToEuros<'_>,
) -> DepositTally {
    let mut tally = DepositTally::default();
    let counted_from = match &facts.deposits_baseline {
        Some(baseline) => baseline.as_of.succ_opt(),
        None => facts.opening_date,
    };
    if facts.deposits_baseline.is_none() && facts.opening_date.is_none() {
        tally.notes.push(CeilingNote::OpeningDateUnknown);
    }
    tally.counted_from = counted_from;
    let mut used = Decimal::ZERO;
    for activity in versements(activities) {
        if activity.account_id != account.id {
            continue;
        }
        let date = activity_date_in_tz(activity.activity_instant, tz);
        if counted_from.is_some_and(|from| date < from) {
            continue;
        }
        let Some(amount) = activity.amount else {
            continue;
        };
        match to_euros(amount, &activity.currency, Some(date)) {
            Some(euros) => {
                used += euros;
                tally.count += 1;
            }
            None => {
                if !tally.notes.contains(&CeilingNote::ConversionMissing) {
                    tally.notes.push(CeilingNote::ConversionMissing);
                }
            }
        }
    }
    if let Some(baseline) = &facts.deposits_baseline {
        used += baseline.amount;
        tally.baseline = Some(baseline.amount);
    }
    if tally.count == 0 && tally.baseline.is_none() {
        if account.tracking_mode == TrackingMode::Holdings {
            tally.notes.push(CeilingNote::HoldingsTracked);
            return tally;
        }
        tally.notes.push(CeilingNote::NoDepositsRecorded);
    }
    tally.used = Some(used);
    tally
}

/// The latest balance of an account, in its currency, and its day.
#[derive(Debug, Clone, PartialEq)]
pub struct Balance {
    pub value: Decimal,
    pub currency: String,
    pub valued_on: NaiveDate,
}

fn add_note(notes: &mut Vec<CeilingNote>, note: CeilingNote) {
    if !notes.contains(&note) {
        notes.push(note);
    }
}

/// Builds the overviews of `only` (or of every account), from the
/// versement activities of [`NeededData::deposit_account_ids`] and the
/// latest balances of [`NeededData::balance_account_ids`].
pub fn build_overviews(
    inputs: &OverviewInputs<'_>,
    only: Option<&str>,
    flows: &[EnvelopeFlowActivity],
    balances: &HashMap<String, Balance>,
    to_euros: &ToEuros<'_>,
) -> Vec<AccountEnvelopeOverview> {
    let needed = needed_data(inputs, only);
    let mut tallies: HashMap<String, DepositTally> = HashMap::new();
    for id in &needed.deposit_account_ids {
        let (Some(account), Some(envelope)) = (
            inputs.accounts.iter().find(|a| &a.id == id),
            envelope_of(inputs, id),
        ) else {
            continue;
        };
        let own: Vec<EnvelopeFlowActivity> = flows
            .iter()
            .filter(|activity| &activity.account_id == id)
            .cloned()
            .collect();
        tallies.insert(
            id.clone(),
            tally_deposits(account, &envelope.facts, &own, inputs.tz, to_euros),
        );
    }

    wanted(inputs, only)
        .into_iter()
        .map(|account| {
            let Some(envelope) = envelope_of(inputs, &account.id) else {
                return AccountEnvelopeOverview {
                    account: summary(account),
                    envelope: None,
                    suggestion: suggest_envelope(&account.name, &account.account_type),
                    seniority: None,
                    fill: None,
                };
            };
            let in_force = rules_in_force(inputs.rules, envelope.facts.envelope_type, inputs.today);
            let seniority = envelope
                .facts
                .seniority_start()
                .map(|since| seniority(since, inputs.today, &in_force));
            let fill = in_force
                .iter()
                .find(|rule| rule.kind.is_ceiling())
                .and_then(|rule| fill(inputs, envelope, rule, &tallies, balances, to_euros));
            AccountEnvelopeOverview {
                account: summary(account),
                envelope: Some(envelope.clone()),
                suggestion: None,
                seniority,
                fill,
            }
        })
        .collect()
}

fn fill(
    inputs: &OverviewInputs<'_>,
    envelope: &AccountEnvelope,
    rule: &EnvelopeRule,
    tallies: &HashMap<String, DepositTally>,
    balances: &HashMap<String, Balance>,
    to_euros: &ToEuros<'_>,
) -> Option<CeilingFill> {
    let mut fill = CeilingFill {
        kind: rule.kind,
        basis: CeilingBasis::Deposits,
        ceiling: rule.value,
        currency: RULES_CURRENCY.to_string(),
        used: None,
        remaining: None,
        valued_on: None,
        shared_ceiling: None,
        shared_with_account_ids: Vec::new(),
        counted_from: None,
        deposit_count: 0,
        baseline_amount: None,
        notes: Vec::new(),
        rule_effective_from: rule.effective_from,
        rule_source_url: rule.source_url.clone(),
    };
    match rule.kind {
        EnvelopeRuleKind::DepositCeiling | EnvelopeRuleKind::CombinedDepositCeiling => {
            let own = tallies.get(&envelope.account_id)?;
            fill.used = own.used;
            fill.counted_from = own.counted_from;
            fill.deposit_count = own.count;
            fill.baseline_amount = own.baseline;
            fill.notes = own.notes.clone();
            fill.remaining = fill.used.map(|used| remaining(rule.value, used));
            match ceiling_partner(inputs, envelope) {
                CeilingPartner::Alone => {}
                CeilingPartner::HolderNeeded => {
                    add_note(&mut fill.notes, CeilingNote::HolderNeeded)
                }
                CeilingPartner::Shared(partner) => {
                    let other = tallies.get(&partner);
                    if rule.kind == EnvelopeRuleKind::CombinedDepositCeiling {
                        // The PEA-PME: its ceiling counts the PEA's versements
                        // too, and is unknown when the PEA's are.
                        if let Some(other) = other {
                            fill.deposit_count += other.count;
                            for note in &other.notes {
                                add_note(&mut fill.notes, *note);
                            }
                        }
                        fill.used = match (fill.used, other.and_then(|o| o.used)) {
                            (Some(own), Some(theirs)) => Some(own + theirs),
                            _ => None,
                        };
                        if other.and_then(|o| o.used).is_none() {
                            add_note(&mut fill.notes, CeilingNote::SharedCeilingUnmeasured);
                        }
                        fill.remaining = fill.used.map(|used| remaining(rule.value, used));
                        fill.shared_with_account_ids.push(partner);
                    } else if let Some(combined) = combined_rule(inputs) {
                        // The PEA: its own ceiling, and the shared one with
                        // its PEA-PME; the smaller room is the room left.
                        fill.shared_with_account_ids.push(partner);
                        match (fill.used, other.and_then(|o| o.used)) {
                            (Some(own), Some(theirs)) => {
                                let shared_used = own + theirs;
                                let shared_room = remaining(combined.value, shared_used);
                                fill.shared_ceiling = Some(SharedCeiling {
                                    ceiling: combined.value,
                                    used: shared_used,
                                });
                                if fill.remaining.is_some_and(|room| shared_room < room) {
                                    fill.remaining = Some(shared_room);
                                    add_note(&mut fill.notes, CeilingNote::SharedCeilingLimits);
                                }
                            }
                            (Some(_), None) => {
                                add_note(&mut fill.notes, CeilingNote::SharedCeilingUnmeasured)
                            }
                            (None, _) => {}
                        }
                    }
                }
            }
        }
        EnvelopeRuleKind::BalanceCeiling => {
            fill.basis = CeilingBasis::Balance;
            match balances.get(&envelope.account_id) {
                Some(balance) => {
                    fill.valued_on = Some(balance.valued_on);
                    fill.used = to_euros(balance.value, &balance.currency, None);
                    if fill.used.is_none() {
                        fill.notes.push(CeilingNote::ConversionMissing);
                    }
                }
                None => fill.notes.push(CeilingNote::NoValuation),
            }
            if fill.used.is_some_and(|used| used > rule.value) {
                fill.notes.push(CeilingNote::InterestCanExceed);
            }
            fill.remaining = fill.used.map(|used| remaining(rule.value, used));
        }
        _ => return None,
    }
    Some(fill)
}
