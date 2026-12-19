use std::collections::HashMap;

use chrono::{NaiveDate, TimeZone, Utc};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

use super::*;
use crate::accounts::{account_types, Account, TrackingMode};

fn day(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

fn rule(envelope_type: EnvelopeType, kind: EnvelopeRuleKind, value: Decimal) -> EnvelopeRule {
    EnvelopeRule {
        envelope_type,
        kind,
        value,
        effective_from: day(2026, 1, 1),
        source_url: None,
    }
}

fn rules() -> Vec<EnvelopeRule> {
    vec![
        rule(
            EnvelopeType::Pea,
            EnvelopeRuleKind::DepositCeiling,
            dec!(150000),
        ),
        rule(EnvelopeType::Pea, EnvelopeRuleKind::MilestoneYears, dec!(5)),
        rule(
            EnvelopeType::PeaPme,
            EnvelopeRuleKind::CombinedDepositCeiling,
            dec!(225000),
        ),
        rule(
            EnvelopeType::AssuranceVie,
            EnvelopeRuleKind::MilestoneYears,
            dec!(8),
        ),
        rule(
            EnvelopeType::LivretA,
            EnvelopeRuleKind::BalanceCeiling,
            dec!(22950),
        ),
    ]
}

fn account(id: &str, name: &str, account_type: &str) -> Account {
    Account {
        id: id.to_string(),
        name: name.to_string(),
        account_type: account_type.to_string(),
        currency: "EUR".to_string(),
        is_active: true,
        tracking_mode: TrackingMode::Transactions,
        ..Default::default()
    }
}

fn envelope(account_id: &str, facts: EnvelopeFacts) -> AccountEnvelope {
    AccountEnvelope {
        account_id: account_id.to_string(),
        facts,
        created_at: Utc::now().naive_utc(),
        updated_at: Utc::now().naive_utc(),
    }
}

fn flow(
    id: &str,
    account_id: &str,
    kind: &str,
    on: NaiveDate,
    amount: Decimal,
) -> EnvelopeFlowActivity {
    EnvelopeFlowActivity {
        id: id.to_string(),
        account_id: account_id.to_string(),
        activity_type: kind.to_string(),
        activity_instant: Utc.from_utc_datetime(&on.and_hms_opt(12, 0, 0).unwrap()),
        amount: Some(amount),
        currency: "EUR".to_string(),
        metadata: None,
        source_group_id: None,
    }
}

fn euros_only(amount: Decimal, currency: &str, _: Option<NaiveDate>) -> Option<Decimal> {
    (currency == "EUR").then_some(amount)
}

fn overview_of(
    accounts: &[Account],
    envelopes: &[AccountEnvelope],
    flows: &[EnvelopeFlowActivity],
    balances: &HashMap<String, Balance>,
    only: &str,
) -> AccountEnvelopeOverview {
    let rules = rules();
    let inputs = OverviewInputs {
        accounts,
        envelopes,
        rules: &rules,
        today: day(2026, 12, 19),
        tz: chrono_tz::Europe::Paris,
    };
    build_overviews(&inputs, Some(only), flows, balances, &euros_only)
        .into_iter()
        .next()
        .unwrap()
}

// --- Seniority -----------------------------------------------------------

#[test]
fn seniority_counts_whole_years_and_months_with_the_milestone() {
    let s = seniority(day(2023, 8, 12), day(2026, 12, 19), &rules()[..2]);
    assert_eq!((s.years, s.months), (3, 4));
    let milestone = s.milestone.unwrap();
    assert_eq!(milestone.years, 5);
    assert_eq!(milestone.date, day(2028, 8, 12));
    assert!(!milestone.reached);
}

#[test]
fn seniority_milestone_is_reached_on_the_anniversary_day() {
    let pea = &rules()[..2];
    assert!(
        seniority(day(2021, 12, 19), day(2026, 12, 19), pea)
            .milestone
            .unwrap()
            .reached
    );
    assert!(
        !seniority(day(2021, 12, 20), day(2026, 12, 19), pea)
            .milestone
            .unwrap()
            .reached
    );
}

#[test]
fn seniority_from_29_february_lands_on_28_february_in_common_years() {
    let s = seniority(day(2024, 2, 29), day(2029, 2, 28), &rules()[..2]);
    assert_eq!(s.milestone.as_ref().unwrap().date, day(2029, 2, 28));
    assert!(s.milestone.unwrap().reached);
    assert_eq!((s.years, s.months), (5, 0));
    // One day earlier, a month is still missing.
    let before = seniority(day(2024, 2, 29), day(2029, 2, 27), &rules()[..2]);
    assert_eq!((before.years, before.months), (4, 11));
    // Leap year to leap year keeps the 29th.
    assert_eq!(add_months_clamped(day(2024, 2, 29), 48), day(2028, 2, 29));
}

#[test]
fn whole_months_handle_month_ends_and_dates_before_the_start() {
    assert_eq!(whole_months_between(day(2026, 1, 31), day(2026, 2, 28)), 1);
    assert_eq!(whole_months_between(day(2026, 1, 31), day(2026, 2, 27)), 0);
    assert_eq!(whole_months_between(day(2026, 5, 1), day(2026, 4, 1)), 0);
    assert_eq!(whole_months_between(day(2026, 5, 1), day(2026, 5, 1)), 0);
}

#[test]
fn types_without_a_milestone_have_none() {
    let s = seniority(day(2020, 1, 1), day(2026, 12, 19), &[]);
    assert!(s.milestone.is_none());
    assert_eq!(s.years, 6);
}

#[test]
fn assurance_vie_seniority_starts_at_the_first_versement() {
    let mut facts = EnvelopeFacts::new(EnvelopeType::AssuranceVie);
    facts.opening_date = Some(day(2018, 3, 1));
    facts.first_deposit_date = Some(day(2018, 6, 15));
    assert_eq!(facts.seniority_start(), Some(day(2018, 6, 15)));
    facts.first_deposit_date = None;
    assert_eq!(facts.seniority_start(), Some(day(2018, 3, 1)));
    // Other types keep the opening date, and drop the field when stored.
    let mut pea = EnvelopeFacts::new(EnvelopeType::Pea);
    pea.opening_date = Some(day(2019, 1, 1));
    pea.first_deposit_date = Some(day(2019, 5, 1));
    let pea = pea.normalized();
    assert_eq!(pea.first_deposit_date, None);
    assert_eq!(pea.seniority_start(), Some(day(2019, 1, 1)));
}

// --- Validation ------------------------------------------------------------

#[test]
fn facts_validation_refuses_future_dates_and_bad_fees() {
    let today = day(2026, 12, 19);
    let mut facts = EnvelopeFacts::new(EnvelopeType::Pea);
    facts.opening_date = Some(day(2027, 1, 1));
    assert!(facts.validate(today).is_err());
    facts.opening_date = Some(day(2020, 1, 1));
    assert!(facts.validate(today).is_ok());
    facts.fees.management_fee_pct = Some(dec!(-0.1));
    assert!(facts.validate(today).is_err());
    facts.fees.management_fee_pct = Some(dec!(0.6));
    facts.fees.custody_fee_amount = Some(dec!(-1));
    assert!(facts.validate(today).is_err());
    facts.fees.custody_fee_amount = None;
    facts.deposits_baseline = Some(DepositsBaseline {
        amount: dec!(1000),
        as_of: day(2019, 12, 31),
    });
    assert!(facts.validate(today).is_err(), "baseline before opening");

    let mut av = EnvelopeFacts::new(EnvelopeType::AssuranceVie);
    av.opening_date = Some(day(2020, 1, 1));
    av.first_deposit_date = Some(day(2019, 1, 1));
    assert!(
        av.validate(today).is_err(),
        "first versement before opening"
    );
}

#[test]
fn rules_validation_refuses_zero_ceilings_and_partial_years() {
    let mut r = rule(EnvelopeType::Pea, EnvelopeRuleKind::DepositCeiling, dec!(0));
    assert!(r.validate().is_err());
    r.value = dec!(150000);
    assert!(r.validate().is_ok());
    let partial = rule(
        EnvelopeType::Pea,
        EnvelopeRuleKind::MilestoneYears,
        dec!(5.5),
    );
    assert!(partial.validate().is_err());
    let set = EnvelopeRuleSet {
        effective_from: day(2027, 1, 1),
        rules: vec![
            EnvelopeRuleInput {
                envelope_type: EnvelopeType::LivretA,
                kind: EnvelopeRuleKind::BalanceCeiling,
                value: dec!(25000),
                source_url: None,
            },
            EnvelopeRuleInput {
                envelope_type: EnvelopeType::LivretA,
                kind: EnvelopeRuleKind::BalanceCeiling,
                value: dec!(30000),
                source_url: None,
            },
        ],
    };
    assert!(validate_rule_set(&set).is_err(), "set twice");
}

#[test]
fn each_envelope_takes_only_its_own_rule_kinds() {
    let input = |envelope_type, kind| EnvelopeRuleInput {
        envelope_type,
        kind,
        value: dec!(1000),
        source_url: None,
    };
    let refused = [
        // The shared ceiling belongs to the PEA-PME's rules.
        (EnvelopeType::Pea, EnvelopeRuleKind::CombinedDepositCeiling),
        // A second ceiling next to the PEA's own.
        (EnvelopeType::Pea, EnvelopeRuleKind::BalanceCeiling),
        (EnvelopeType::LivretA, EnvelopeRuleKind::DepositCeiling),
        (EnvelopeType::Cto, EnvelopeRuleKind::DepositCeiling),
    ];
    for (envelope_type, kind) in refused {
        let set = EnvelopeRuleSet {
            effective_from: day(2027, 1, 1),
            rules: vec![input(envelope_type, kind)],
        };
        assert!(
            validate_rule_set(&set).is_err(),
            "{envelope_type} {}",
            kind.as_str()
        );
    }
    // Every seeded rule is allowed.
    let seeded = EnvelopeRuleSet {
        effective_from: day(2027, 1, 1),
        rules: rules()
            .into_iter()
            .map(|r| EnvelopeRuleInput {
                value: r.value,
                ..input(r.envelope_type, r.kind)
            })
            .collect(),
    };
    assert!(validate_rule_set(&seeded).is_ok());
}

#[test]
fn rules_in_force_take_the_latest_dated_rule_and_fall_back_to_the_earliest() {
    let mut all = rules();
    all.push(EnvelopeRule {
        effective_from: day(2027, 2, 1),
        ..rule(
            EnvelopeType::LivretA,
            EnvelopeRuleKind::BalanceCeiling,
            dec!(27000),
        )
    });
    let value = |on| {
        rules_in_force(&all, EnvelopeType::LivretA, on)
            .into_iter()
            .find(|r| r.kind == EnvelopeRuleKind::BalanceCeiling)
            .unwrap()
            .value
    };
    assert_eq!(value(day(2026, 12, 19)), dec!(22950));
    assert_eq!(value(day(2027, 2, 1)), dec!(27000));
    assert_eq!(value(day(2010, 1, 1)), dec!(22950));
    assert!(rules_in_force(&all, EnvelopeType::Cto, day(2026, 12, 19)).is_empty());
}

// --- Suggestions -------------------------------------------------------------

#[test]
fn suggestions_come_from_the_name_first() {
    let cases = [
        ("PEA Boursorama", EnvelopeType::Pea),
        ("pea-pme", EnvelopeType::PeaPme),
        ("Mon assurance-vie", EnvelopeType::AssuranceVie),
        ("Assurance Vie Linxea", EnvelopeType::AssuranceVie),
        ("PER individuel", EnvelopeType::Per),
        ("Compte-titres", EnvelopeType::Cto),
        ("Livret A", EnvelopeType::LivretA),
        ("Livret Bleu", EnvelopeType::LivretA),
        ("LDDS", EnvelopeType::Ldds),
        ("Livret d'épargne populaire", EnvelopeType::Lep),
        ("Livret Jeune", EnvelopeType::LivretJeune),
        ("PEL 2019", EnvelopeType::Pel),
        ("Compte épargne logement", EnvelopeType::Cel),
        ("Compte à terme", EnvelopeType::CompteATerme),
        ("Compte courant joint", EnvelopeType::CompteCourant),
        ("Ledger", EnvelopeType::CryptoWallet),
        ("Kraken", EnvelopeType::CryptoPlatform),
    ];
    for (name, expected) in cases {
        let suggestion = suggest_envelope(name, account_types::SECURITIES).unwrap();
        assert_eq!(suggestion.envelope_type, expected, "{name}");
        assert_eq!(suggestion.confidence, SuggestionConfidence::Name, "{name}");
    }
}

#[test]
fn names_read_the_same_with_or_without_small_words() {
    let cases = [
        (
            "Plan Épargne en Actions",
            account_types::SECURITIES,
            EnvelopeType::Pea,
        ),
        (
            "Plan d'épargne en actions",
            account_types::SECURITIES,
            EnvelopeType::Pea,
        ),
        (
            "Plan d'Épargne Logement",
            account_types::CASH,
            EnvelopeType::Pel,
        ),
        (
            "Compte d'épargne logement",
            account_types::CASH,
            EnvelopeType::Cel,
        ),
        (
            "Livret de développement durable",
            account_types::CASH,
            EnvelopeType::Ldds,
        ),
    ];
    for (name, account_type, expected) in cases {
        let suggestion = suggest_envelope(name, account_type).unwrap();
        assert_eq!(suggestion.envelope_type, expected, "{name}");
        assert_eq!(suggestion.confidence, SuggestionConfidence::Name, "{name}");
    }
}

#[test]
fn suggestions_do_not_match_inside_words_and_fall_back_to_the_type() {
    // "Personnel" holds "per", "Pearl" holds "pea": neither is a word.
    let personal = suggest_envelope("Personnel", account_types::CASH).unwrap();
    assert_eq!(personal.envelope_type, EnvelopeType::CompteCourant);
    assert_eq!(personal.confidence, SuggestionConfidence::AccountType);
    let pearl = suggest_envelope("Pearl", account_types::SECURITIES).unwrap();
    assert_eq!(pearl.envelope_type, EnvelopeType::Cto);
    assert_eq!(
        suggest_envelope("Wallet", account_types::CRYPTOCURRENCY)
            .unwrap()
            .envelope_type,
        EnvelopeType::CryptoWallet
    );
    assert!(suggest_envelope("Carte", account_types::CREDIT_CARD).is_none());
}

// --- Ceilings ------------------------------------------------------------------

fn pea_facts(opening: Option<NaiveDate>) -> EnvelopeFacts {
    EnvelopeFacts {
        opening_date: opening,
        ..EnvelopeFacts::new(EnvelopeType::Pea)
    }
}

#[test]
fn pea_ceiling_counts_versements_since_opening_and_retraits_give_no_room_back() {
    let accounts = [account("pea", "PEA", account_types::SECURITIES)];
    let envelopes = [envelope("pea", pea_facts(Some(day(2020, 3, 12))))];
    let flows = [
        flow("d1", "pea", "DEPOSIT", day(2020, 3, 12), dec!(10000)),
        flow("d2", "pea", "DEPOSIT", day(2021, 6, 1), dec!(20000)),
        flow("w1", "pea", "WITHDRAWAL", day(2026, 1, 5), dec!(15000)),
        flow("o1", "pea", "TRANSFER_OUT", day(2026, 2, 5), dec!(5000)),
        flow("d3", "pea", "DEPOSIT", day(2026, 3, 1), dec!(1000)),
        // Before the opening date: not counted.
        flow("old", "pea", "DEPOSIT", day(2019, 1, 1), dec!(999)),
        // Dividends are not versements.
        flow("div", "pea", "DIVIDEND", day(2024, 1, 1), dec!(300)),
    ];
    let o = overview_of(&accounts, &envelopes, &flows, &HashMap::new(), "pea");
    let fill = o.fill.unwrap();
    assert_eq!(fill.kind, EnvelopeRuleKind::DepositCeiling);
    assert_eq!(fill.used, Some(dec!(31000)));
    assert_eq!(fill.remaining, Some(dec!(119000)));
    assert_eq!(fill.deposit_count, 3);
    assert_eq!(fill.counted_from, Some(day(2020, 3, 12)));
    assert!(fill.notes.is_empty());
    let seniority = o.seniority.unwrap();
    assert_eq!((seniority.years, seniority.months), (6, 9));
    assert!(seniority.milestone.unwrap().reached);
}

#[test]
fn unknown_opening_date_counts_every_recorded_versement_and_says_so() {
    let accounts = [account("pea", "PEA", account_types::SECURITIES)];
    let envelopes = [envelope("pea", pea_facts(None))];
    let flows = [
        flow("old", "pea", "DEPOSIT", day(2015, 1, 1), dec!(5000)),
        flow("new", "pea", "DEPOSIT", day(2025, 1, 1), dec!(5000)),
    ];
    let o = overview_of(&accounts, &envelopes, &flows, &HashMap::new(), "pea");
    assert!(o.seniority.is_none());
    let fill = o.fill.unwrap();
    assert_eq!(fill.used, Some(dec!(10000)));
    assert_eq!(fill.counted_from, None);
    assert_eq!(fill.notes, vec![CeilingNote::OpeningDateUnknown]);
}

#[test]
fn a_baseline_replaces_the_versements_up_to_its_date() {
    let accounts = [account("pea", "PEA", account_types::SECURITIES)];
    let mut facts = pea_facts(Some(day(2012, 5, 1)));
    facts.deposits_baseline = Some(DepositsBaseline {
        amount: dec!(80000),
        as_of: day(2024, 12, 31),
    });
    let envelopes = [envelope("pea", facts)];
    let flows = [
        flow(
            "in-baseline",
            "pea",
            "DEPOSIT",
            day(2024, 12, 31),
            dec!(1000),
        ),
        flow("after", "pea", "DEPOSIT", day(2025, 1, 1), dec!(2000)),
    ];
    let fill = overview_of(&accounts, &envelopes, &flows, &HashMap::new(), "pea")
        .fill
        .unwrap();
    assert_eq!(fill.used, Some(dec!(82000)));
    assert_eq!(fill.baseline_amount, Some(dec!(80000)));
    assert_eq!(fill.counted_from, Some(day(2025, 1, 1)));
    assert_eq!(fill.deposit_count, 1);
}

#[test]
fn transfers_in_count_unless_they_come_from_the_same_account() {
    let mut external = flow("ext", "pea", "TRANSFER_IN", day(2025, 1, 1), dec!(100));
    external.metadata = Some(r#"{"flow":{"is_external":true}}"#.to_string());
    let mut unlinked = flow("unl", "pea", "TRANSFER_IN", day(2025, 1, 2), dec!(200));
    unlinked.metadata = None;
    let mut from_checking = flow("chk", "pea", "TRANSFER_IN", day(2025, 1, 3), dec!(400));
    from_checking.source_group_id = Some("g1".to_string());
    let mut inside_out = flow("io", "pea", "TRANSFER_OUT", day(2025, 1, 4), dec!(800));
    inside_out.source_group_id = Some("g2".to_string());
    let mut inside_in = flow("ii", "pea", "TRANSFER_IN", day(2025, 1, 4), dec!(800));
    inside_in.source_group_id = Some("g2".to_string());
    let mut credit = flow("cr", "pea", "CREDIT", day(2025, 1, 5), dec!(1600));
    credit.metadata = Some(r#"{"flow":{"is_external":true}}"#.to_string());
    let internal_credit = flow("ci", "pea", "CREDIT", day(2025, 1, 6), dec!(3200));
    let flows = [
        external,
        unlinked,
        from_checking,
        inside_out,
        inside_in,
        credit,
        internal_credit,
    ];
    let counted: Vec<&str> = versements(&flows).iter().map(|a| a.id.as_str()).collect();
    // An unflagged transfer in is still money coming into the envelope.
    assert_eq!(counted, vec!["ext", "unl", "chk", "cr"]);
}

#[test]
fn pea_pme_shares_its_ceiling_with_the_same_holders_pea_only() {
    let accounts = [
        account("pea", "PEA", account_types::SECURITIES),
        account("pme", "PEA-PME", account_types::SECURITIES),
        account("pea-2", "PEA conjoint", account_types::SECURITIES),
    ];
    let envelopes = [
        envelope("pea", held(pea_facts(Some(day(2020, 1, 1))), Some("A"))),
        envelope("pme", held(pme_facts(), Some("a "))),
        envelope("pea-2", held(pea_facts(Some(day(2020, 1, 1))), Some("B"))),
    ];
    let flows = [
        flow("a", "pea", "DEPOSIT", day(2022, 1, 1), dec!(100000)),
        flow("b", "pme", "DEPOSIT", day(2022, 1, 1), dec!(50000)),
        flow("c", "pea-2", "DEPOSIT", day(2022, 1, 1), dec!(70000)),
    ];
    let fill = overview_of(&accounts, &envelopes, &flows, &HashMap::new(), "pme")
        .fill
        .unwrap();
    assert_eq!(fill.kind, EnvelopeRuleKind::CombinedDepositCeiling);
    assert_eq!(fill.used, Some(dec!(150000)));
    assert_eq!(fill.remaining, Some(dec!(75000)));
    assert_eq!(fill.shared_with_account_ids, vec!["pea".to_string()]);
    assert!(fill.notes.is_empty());
}

fn pme_facts() -> EnvelopeFacts {
    EnvelopeFacts {
        opening_date: Some(day(2021, 1, 1)),
        ..EnvelopeFacts::new(EnvelopeType::PeaPme)
    }
}

fn held(mut facts: EnvelopeFacts, holder: Option<&str>) -> EnvelopeFacts {
    facts.holder = holder.map(str::to_string);
    facts
}

#[test]
fn a_pea_has_the_smaller_room_of_its_ceiling_and_the_shared_one() {
    let accounts = [
        account("pea", "PEA", account_types::SECURITIES),
        account("pme", "PEA-PME", account_types::SECURITIES),
    ];
    let envelopes = [
        envelope("pea", pea_facts(Some(day(2020, 1, 1)))),
        envelope("pme", pme_facts()),
    ];
    // 100 000 on the PEA and 125 000 on the PEA-PME reach 225 000.
    let flows = [
        flow("a", "pea", "DEPOSIT", day(2022, 1, 1), dec!(100000)),
        flow("b", "pme", "DEPOSIT", day(2022, 1, 1), dec!(125000)),
    ];
    let fill = overview_of(&accounts, &envelopes, &flows, &HashMap::new(), "pea")
        .fill
        .unwrap();
    assert_eq!(fill.kind, EnvelopeRuleKind::DepositCeiling);
    assert_eq!(fill.used, Some(dec!(100000)));
    assert_eq!(fill.remaining, Some(Decimal::ZERO));
    assert_eq!(
        fill.shared_ceiling,
        Some(SharedCeiling {
            ceiling: dec!(225000),
            used: dec!(225000),
        })
    );
    assert_eq!(fill.shared_with_account_ids, vec!["pme".to_string()]);
    assert_eq!(fill.notes, vec![CeilingNote::SharedCeilingLimits]);

    // When the PEA's own ceiling is the nearer one, it stays the room.
    let flows = [
        flow("a", "pea", "DEPOSIT", day(2022, 1, 1), dec!(140000)),
        flow("b", "pme", "DEPOSIT", day(2022, 1, 1), dec!(10000)),
    ];
    let fill = overview_of(&accounts, &envelopes, &flows, &HashMap::new(), "pea")
        .fill
        .unwrap();
    assert_eq!(fill.remaining, Some(dec!(10000)));
    assert!(fill.notes.is_empty());
}

#[test]
fn the_holder_decides_who_shares_the_combined_ceiling() {
    let accounts = [
        account("pea", "PEA", account_types::SECURITIES),
        account("pme", "PEA-PME", account_types::SECURITIES),
        account("pea-2", "PEA 2", account_types::SECURITIES),
    ];
    let flows = [
        flow("a", "pea", "DEPOSIT", day(2022, 1, 1), dec!(100000)),
        flow("b", "pme", "DEPOSIT", day(2022, 1, 1), dec!(50000)),
        flow("c", "pea-2", "DEPOSIT", day(2022, 1, 1), dec!(70000)),
    ];
    let pme_fill = |envelopes: &[AccountEnvelope]| {
        overview_of(&accounts, envelopes, &flows, &HashMap::new(), "pme")
            .fill
            .unwrap()
    };

    // Two PEA without a holder: whose PEA-PME it is cannot be told.
    let fill = pme_fill(&[
        envelope("pea", pea_facts(Some(day(2020, 1, 1)))),
        envelope("pme", pme_facts()),
        envelope("pea-2", pea_facts(Some(day(2020, 1, 1)))),
    ]);
    assert_eq!(fill.used, Some(dec!(50000)));
    assert!(fill.shared_with_account_ids.is_empty());
    assert_eq!(fill.notes, vec![CeilingNote::HolderNeeded]);

    // A PEA-PME without a holder next to two named PEA: the same.
    let fill = pme_fill(&[
        envelope("pea", held(pea_facts(Some(day(2020, 1, 1))), Some("A"))),
        envelope("pme", pme_facts()),
        envelope("pea-2", held(pea_facts(Some(day(2020, 1, 1))), Some("B"))),
    ]);
    assert!(fill.shared_with_account_ids.is_empty());
    assert_eq!(fill.notes, vec![CeilingNote::HolderNeeded]);

    // A holder entered on one side only, and no one else: they share.
    let fill = pme_fill(&[
        envelope("pea", held(pea_facts(Some(day(2020, 1, 1))), Some("A"))),
        envelope("pme", pme_facts()),
    ]);
    assert_eq!(fill.used, Some(dec!(150000)));
    assert_eq!(fill.shared_with_account_ids, vec!["pea".to_string()]);
    assert!(fill.notes.is_empty());
}

#[test]
fn the_combined_ceiling_carries_the_peas_notes_and_is_unknown_with_it() {
    let mut pea = account("pea", "PEA", account_types::SECURITIES);
    pea.tracking_mode = TrackingMode::Holdings;
    let accounts = [pea, account("pme", "PEA-PME", account_types::SECURITIES)];
    let envelopes = [
        envelope("pea", pea_facts(Some(day(2020, 1, 1)))),
        envelope("pme", pme_facts()),
    ];
    let flows = [flow("b", "pme", "DEPOSIT", day(2022, 1, 1), dec!(50000))];
    let fill = overview_of(&accounts, &envelopes, &flows, &HashMap::new(), "pme")
        .fill
        .unwrap();
    assert_eq!(fill.used, None);
    assert_eq!(fill.remaining, None);
    assert_eq!(
        fill.notes,
        vec![
            CeilingNote::HoldingsTracked,
            CeilingNote::SharedCeilingUnmeasured
        ]
    );
}

#[test]
fn livret_ceiling_reads_the_balance_and_notes_interest_above_it() {
    let accounts = [account("la", "Livret A", account_types::CASH)];
    let envelopes = [envelope("la", EnvelopeFacts::new(EnvelopeType::LivretA))];
    let mut balances = HashMap::new();
    balances.insert(
        "la".to_string(),
        Balance {
            value: dec!(23100),
            currency: "EUR".to_string(),
            valued_on: day(2026, 12, 18),
        },
    );
    let fill = overview_of(&accounts, &envelopes, &[], &balances, "la")
        .fill
        .unwrap();
    assert_eq!(fill.basis, CeilingBasis::Balance);
    assert_eq!(fill.used, Some(dec!(23100)));
    assert_eq!(fill.valued_on, Some(day(2026, 12, 18)));
    assert_eq!(fill.remaining, Some(Decimal::ZERO));
    assert_eq!(fill.notes, vec![CeilingNote::InterestCanExceed]);

    let none = overview_of(&accounts, &envelopes, &[], &HashMap::new(), "la")
        .fill
        .unwrap();
    assert_eq!(none.used, None);
    assert_eq!(none.valued_on, None);
    assert_eq!(none.notes, vec![CeilingNote::NoValuation]);
}

#[test]
fn holdings_tracked_accounts_without_versements_have_no_fill_amount() {
    let mut pea = account("pea", "PEA", account_types::SECURITIES);
    pea.tracking_mode = TrackingMode::Holdings;
    let envelopes = [envelope("pea", pea_facts(Some(day(2020, 1, 1))))];
    let fill = overview_of(&[pea], &envelopes, &[], &HashMap::new(), "pea")
        .fill
        .unwrap();
    assert_eq!(fill.used, None);
    assert_eq!(fill.notes, vec![CeilingNote::HoldingsTracked]);
}

#[test]
fn versements_in_another_currency_convert_or_are_noted() {
    let mut accounts = [account("pea", "PEA", account_types::SECURITIES)];
    accounts[0].currency = "USD".to_string();
    let envelopes = [envelope("pea", pea_facts(Some(day(2020, 1, 1))))];
    let mut usd = flow("usd", "pea", "DEPOSIT", day(2022, 1, 1), dec!(100));
    usd.currency = "USD".to_string();
    let fill = overview_of(&accounts, &envelopes, &[usd], &HashMap::new(), "pea")
        .fill
        .unwrap();
    assert_eq!(fill.used, Some(Decimal::ZERO));
    assert!(fill.notes.contains(&CeilingNote::ConversionMissing));
}

#[test]
fn accounts_without_an_envelope_get_a_suggestion_and_no_fill() {
    let accounts = [account("x", "Livret A", account_types::CASH)];
    let o = overview_of(&accounts, &[], &[], &HashMap::new(), "x");
    assert!(o.envelope.is_none());
    assert_eq!(o.suggestion.unwrap().envelope_type, EnvelopeType::LivretA);
    assert!(o.fill.is_none());
}

#[test]
fn facts_serialize_in_camel_case_with_screaming_types() {
    let mut facts = EnvelopeFacts::new(EnvelopeType::PeaPme);
    facts.opening_date = Some(day(2020, 2, 29));
    facts.fees.custody_fee_amount = Some(dec!(12.5));
    let json = serde_json::to_value(&facts).unwrap();
    assert_eq!(json["envelopeType"], "PEA_PME");
    assert_eq!(json["openingDate"], "2020-02-29");
    assert_eq!(json["fees"]["custodyFeeAmount"], 12.5);
    let back: EnvelopeFacts = serde_json::from_value(json).unwrap();
    assert_eq!(back, facts);
}
