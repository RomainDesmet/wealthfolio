//! Pure computations on envelopes: seniority, the suggestion from an
//! account's name, and which activities are versements.

use std::collections::HashMap;

use chrono::{Datelike, Months, NaiveDate};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;

use super::envelopes_model::{
    EnvelopeFlowActivity, EnvelopeRule, EnvelopeRuleKind, EnvelopeSuggestion, EnvelopeType,
    Seniority, SeniorityMilestone, SuggestionConfidence,
};
use crate::accounts::account_types;

/// One day of an account's history, after that day's flows: its net
/// contribution and its value, in the account's currency.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BasisDay {
    pub date: NaiveDate,
    pub net_contribution: Decimal,
    pub value: Decimal,
}

/// A withdrawal is valued on its day: further apart than this from the day
/// before, its value is not known.
const BASIS_GAP_DAYS: i64 = 7;

/// What was put in and is still in the envelope, as the law counts it on a
/// partial withdrawal (rachat partiel, retrait): each net versement adds to
/// it; each net withdrawal takes out only its capital share, the withdrawal
/// times the base over the value just before it, the rest being gain.
/// 10 000 put in, worth 12 000, 6 000 withdrawn: the base falls by 5 000,
/// not 6 000. Versements are converted with `to_euros` on their day (the
/// share taken by a withdrawal does not depend on the currency). `None` when
/// the value at a withdrawal is not known (no value, or a gap in the
/// history), a versement cannot be converted, or the history is empty.
pub fn pro_rata_basis(
    days: &[BasisDay],
    to_euros: &dyn Fn(Decimal, NaiveDate) -> Option<Decimal>,
) -> Option<Decimal> {
    let mut days = days.iter();
    let first = days.next()?;
    if first.net_contribution < Decimal::ZERO {
        return None;
    }
    let mut basis = to_euros(first.net_contribution, first.date)?;
    let mut previous = *first;
    for day in days {
        let flow = day.net_contribution - previous.net_contribution;
        if flow > Decimal::ZERO {
            basis += to_euros(flow, day.date)?;
        } else if flow < Decimal::ZERO {
            let withdrawn = -flow;
            // The day's value is after the withdrawal: add it back.
            let before = day.value + withdrawn;
            if before <= Decimal::ZERO || (day.date - previous.date).num_days() > BASIS_GAP_DAYS {
                return None;
            }
            let share = (withdrawn / before).min(Decimal::ONE);
            basis -= basis * share;
        }
        previous = *day;
    }
    Some(basis.max(Decimal::ZERO))
}

/// `date` plus `months`, landing on the last day of the month when the day
/// does not exist (29 February plus one year is 28 February), as French
/// delays counted in months or years do.
pub fn add_months_clamped(date: NaiveDate, months: u32) -> NaiveDate {
    date.checked_add_months(Months::new(months))
        .unwrap_or(NaiveDate::MAX)
}

/// Whole months from `since` to `on`: the largest `n` with
/// `since + n months <= on`. Zero when `on` is before `since`.
pub fn whole_months_between(since: NaiveDate, on: NaiveDate) -> u32 {
    if on <= since {
        return 0;
    }
    let raw = (on.year() - since.year()) * 12 + on.month() as i32 - since.month() as i32;
    let mut months = raw.max(0) as u32;
    while months > 0 && add_months_clamped(since, months) > on {
        months -= 1;
    }
    months
}

/// Seniority on `on`, counted from `since`, with the milestone of the rules
/// in force when the type has one.
pub fn seniority(since: NaiveDate, on: NaiveDate, rules: &[EnvelopeRule]) -> Seniority {
    let months = whole_months_between(since, on);
    let milestone = rules
        .iter()
        .find(|rule| rule.kind == EnvelopeRuleKind::MilestoneYears)
        .and_then(|rule| rule.value.trunc().to_u32())
        .filter(|years| *years > 0)
        .map(|years| {
            let date = add_months_clamped(since, years * 12);
            SeniorityMilestone {
                years,
                date,
                reached: on >= date,
            }
        });
    Seniority {
        since,
        years: months / 12,
        months: months % 12,
        milestone,
    }
}

/// Small words left out of names, so « Plan Épargne en Actions » and « Plan
/// d'épargne en actions » read the same. « a » stays: « Livret A ».
const SMALL_WORDS: &[&str] = &["d", "de", "des", "du", "en", "l", "la", "le"];

/// Lowercase ASCII words of an account name, accents and small words
/// removed.
fn words(name: &str) -> Vec<String> {
    let folded: String = name
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'À' | 'Â' | 'Ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
            'î' | 'ï' | 'Î' | 'Ï' => 'i',
            'ô' | 'ö' | 'Ô' | 'Ö' => 'o',
            'ù' | 'û' | 'ü' | 'Ù' | 'Û' | 'Ü' => 'u',
            'ç' | 'Ç' => 'c',
            other => other.to_ascii_lowercase(),
        })
        .collect();
    folded
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty() && !SMALL_WORDS.contains(word))
        .map(str::to_string)
        .collect()
}

fn has_phrase(words: &[String], phrase: &[&str]) -> bool {
    words.windows(phrase.len()).any(|window| {
        window
            .iter()
            .zip(phrase)
            .all(|(word, wanted)| word == wanted)
    })
}

/// The envelope an account's name names, if any.
fn envelope_from_name(name: &str) -> Option<EnvelopeType> {
    let words = words(name);
    let has = |word: &str| words.iter().any(|w| w == word);
    let phrase = |phrase: &[&str]| has_phrase(&words, phrase);

    if (has("pea") && (has("pme") || phrase(&["pme", "eti"]))) || has("peapme") {
        return Some(EnvelopeType::PeaPme);
    }
    if has("pea") || phrase(&["plan", "epargne", "actions"]) {
        return Some(EnvelopeType::Pea);
    }
    if phrase(&["assurance", "vie"]) || has("assurancevie") || has("av") {
        return Some(EnvelopeType::AssuranceVie);
    }
    if has("per") || has("perin") || phrase(&["epargne", "retraite"]) {
        return Some(EnvelopeType::Per);
    }
    if has("cto") || phrase(&["compte", "titres"]) || phrase(&["compte", "titre"]) {
        return Some(EnvelopeType::Cto);
    }
    // The Livret Bleu is the Livret A of Crédit Mutuel and CIC.
    if phrase(&["livret", "a"]) || phrase(&["livret", "bleu"]) {
        return Some(EnvelopeType::LivretA);
    }
    if has("ldds") || has("ldd") || phrase(&["developpement", "durable"]) {
        return Some(EnvelopeType::Ldds);
    }
    if has("lep") || phrase(&["epargne", "populaire"]) {
        return Some(EnvelopeType::Lep);
    }
    if phrase(&["livret", "jeune"]) {
        return Some(EnvelopeType::LivretJeune);
    }
    if has("pel") || phrase(&["plan", "epargne", "logement"]) {
        return Some(EnvelopeType::Pel);
    }
    if has("cel") || phrase(&["compte", "epargne", "logement"]) {
        return Some(EnvelopeType::Cel);
    }
    if has("cat") || phrase(&["compte", "a", "terme"]) || phrase(&["depot", "a", "terme"]) {
        return Some(EnvelopeType::CompteATerme);
    }
    if phrase(&["compte", "courant"]) || phrase(&["compte", "cheques"]) || has("ccp") {
        return Some(EnvelopeType::CompteCourant);
    }
    if has("ledger") || has("trezor") || has("wallet") || has("metamask") {
        return Some(EnvelopeType::CryptoWallet);
    }
    if [
        "binance", "kraken", "coinbase", "bitstamp", "bitpanda", "bitget",
    ]
    .iter()
    .any(|platform| has(platform))
    {
        return Some(EnvelopeType::CryptoPlatform);
    }
    None
}

/// A best guess for an account: from its name first, then its type.
pub fn suggest_envelope(name: &str, account_type: &str) -> Option<EnvelopeSuggestion> {
    if let Some(envelope_type) = envelope_from_name(name) {
        return Some(EnvelopeSuggestion {
            envelope_type,
            confidence: SuggestionConfidence::Name,
        });
    }
    let envelope_type = match account_type {
        account_types::SECURITIES => EnvelopeType::Cto,
        account_types::CASH => EnvelopeType::CompteCourant,
        account_types::CRYPTOCURRENCY => EnvelopeType::CryptoPlatform,
        _ => return None,
    };
    Some(EnvelopeSuggestion {
        envelope_type,
        confidence: SuggestionConfidence::AccountType,
    })
}

/// Whether an activity's metadata marks it as money from outside the user's
/// accounts.
fn is_external(activity: &EnvelopeFlowActivity) -> bool {
    activity
        .metadata
        .as_ref()
        .and_then(|m| serde_json::from_str::<serde_json::Value>(m).ok())
        .and_then(|v| v.get("flow")?.get("is_external")?.as_bool())
        .unwrap_or(false)
}

/// The activities that are versements into their account: deposits, every
/// transfer in but a move inside the account itself (its transfer out is in
/// the same group), and external credits. Withdrawals and transfers out are
/// never versements and never reduce them.
pub fn versements(activities: &[EnvelopeFlowActivity]) -> Vec<&EnvelopeFlowActivity> {
    let transfer_out_accounts: HashMap<&str, &str> = activities
        .iter()
        .filter(|a| a.activity_type == "TRANSFER_OUT")
        .filter_map(|a| {
            a.source_group_id
                .as_deref()
                .map(|group| (group, a.account_id.as_str()))
        })
        .collect();
    activities
        .iter()
        .filter(|activity| match activity.activity_type.as_str() {
            "DEPOSIT" => true,
            "TRANSFER_IN" => match activity.source_group_id.as_deref() {
                // Out of the same account: a move inside it, not a versement.
                Some(group) => transfer_out_accounts
                    .get(group)
                    .is_none_or(|from| *from != activity.account_id),
                // Money comes into the envelope: a versement, whether or not
                // the import flagged its source as outside.
                None => true,
            },
            "CREDIT" => is_external(activity),
            _ => false,
        })
        .collect()
}

/// `ceiling - used`, never below zero.
pub fn remaining(ceiling: Decimal, used: Decimal) -> Decimal {
    (ceiling - used).max(Decimal::ZERO)
}
