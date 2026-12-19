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
    EnvelopeRuleKind, EnvelopeType, RULES_CURRENCY,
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

fn same_holder(a: &EnvelopeFacts, b: &EnvelopeFacts) -> bool {
    let key = |facts: &EnvelopeFacts| facts.holder.as_deref().map(str::to_lowercase);
    key(a) == key(b)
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

/// The holder's PEA accounts whose versements share a PEA-PME's ceiling.
fn shared_pea_ids(inputs: &OverviewInputs<'_>, envelope: &AccountEnvelope) -> Vec<String> {
    let mut ids: Vec<String> = inputs
        .envelopes
        .iter()
        .filter(|other| {
            other.account_id != envelope.account_id
                && other.facts.envelope_type == EnvelopeType::Pea
                && same_holder(&other.facts, &envelope.facts)
                && inputs.accounts.iter().any(|a| a.id == other.account_id)
        })
        .map(|other| other.account_id.clone())
        .collect();
    ids.sort();
    ids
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
                EnvelopeRuleKind::DepositCeiling => {
                    needed.deposit_account_ids.push(account.id.clone())
                }
                EnvelopeRuleKind::CombinedDepositCeiling => {
                    needed.deposit_account_ids.push(account.id.clone());
                    needed
                        .deposit_account_ids
                        .extend(shared_pea_ids(inputs, envelope));
                }
                EnvelopeRuleKind::BalanceCeiling => {
                    needed.balance_account_ids.push(account.id.clone())
                }
                EnvelopeRuleKind::MilestoneYears => {}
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

/// Builds the overviews of `only` (or of every account), from the
/// versement activities of [`NeededData::deposit_account_ids`] and the
/// latest balances (value, account currency) of
/// [`NeededData::balance_account_ids`].
pub fn build_overviews(
    inputs: &OverviewInputs<'_>,
    only: Option<&str>,
    flows: &[EnvelopeFlowActivity],
    balances: &HashMap<String, (Decimal, String)>,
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
    balances: &HashMap<String, (Decimal, String)>,
    to_euros: &ToEuros<'_>,
) -> Option<CeilingFill> {
    let mut fill = CeilingFill {
        kind: rule.kind,
        basis: CeilingBasis::Deposits,
        ceiling: rule.value,
        currency: RULES_CURRENCY.to_string(),
        used: None,
        remaining: None,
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
            if rule.kind == EnvelopeRuleKind::CombinedDepositCeiling {
                for id in shared_pea_ids(inputs, envelope) {
                    if let Some(other) = tallies.get(&id) {
                        fill.deposit_count += other.count;
                        if let Some(used) = other.used {
                            fill.used = Some(fill.used.unwrap_or_default() + used);
                        }
                    }
                    fill.shared_with_account_ids.push(id);
                }
            }
        }
        EnvelopeRuleKind::BalanceCeiling => {
            fill.basis = CeilingBasis::Balance;
            match balances.get(&envelope.account_id) {
                Some((value, currency)) => {
                    fill.used = to_euros(*value, currency, None);
                    if fill.used.is_none() {
                        fill.notes.push(CeilingNote::ConversionMissing);
                    }
                }
                None => fill.notes.push(CeilingNote::NoValuation),
            }
            if fill.used.is_some_and(|used| used > rule.value) {
                fill.notes.push(CeilingNote::InterestCanExceed);
            }
        }
        EnvelopeRuleKind::MilestoneYears => return None,
    }
    fill.remaining = fill.used.map(|used| remaining(rule.value, used));
    Some(fill)
}
