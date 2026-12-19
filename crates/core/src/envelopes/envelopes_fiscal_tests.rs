//! Latent tax per envelope, milestones, the assurance-vie allowance and
//! reduced rate, rule dates, the fee projection and the tab's assembly.

use std::collections::HashMap;

use chrono::{NaiveDate, Utc};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

use super::envelopes_fiscal_service::{basis_status_known, is_euro_fund};
use super::*;
use crate::accounts::{Account, TrackingMode};
use crate::portfolio::economic_events::BasisStatus;

fn day(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

const TODAY: (i32, u32, u32) = (2026, 12, 19);

fn today() -> NaiveDate {
    day(TODAY.0, TODAY.1, TODAY.2)
}

fn rule(envelope_type: EnvelopeType, kind: EnvelopeRuleKind, value: Decimal) -> EnvelopeRule {
    EnvelopeRule {
        envelope_type,
        kind,
        value,
        effective_from: day(2026, 1, 1),
        source_url: Some("https://www.service-public.gouv.fr/particuliers/vosdroits/F2329".into()),
    }
}

/// The 2026 figures, as the migration seeds them.
fn rules() -> Vec<EnvelopeRule> {
    use EnvelopeRuleKind::*;
    use EnvelopeType::*;
    let mut rules = vec![
        rule(Pea, MilestoneYears, dec!(5)),
        rule(Pea, IncomeTaxPct, dec!(12.8)),
        rule(Pea, SocialChargesPct, dec!(18.6)),
        rule(Pea, IncomeTaxAfterMilestonePct, dec!(0)),
        rule(AssuranceVie, MilestoneYears, dec!(8)),
        rule(AssuranceVie, IncomeTaxPct, dec!(12.8)),
        rule(AssuranceVie, SocialChargesPct, dec!(17.2)),
        rule(AssuranceVie, IncomeTaxAfterMilestonePct, dec!(7.5)),
        rule(AssuranceVie, YearlyAllowanceSingle, dec!(4600)),
        rule(AssuranceVie, YearlyAllowanceCouple, dec!(9200)),
        rule(AssuranceVie, ReducedRatePremiumsCeiling, dec!(150000)),
        rule(Cto, IncomeTaxPct, dec!(12.8)),
        rule(Cto, SocialChargesPct, dec!(18.6)),
        rule(LivretA, IncomeTaxPct, dec!(0)),
        rule(LivretA, SocialChargesPct, dec!(0)),
        rule(Pel, IncomeTaxPct, dec!(12.8)),
        rule(Pel, SocialChargesPct, dec!(17.2)),
    ];
    for crypto in [CryptoWallet, CryptoPlatform] {
        rules.push(rule(crypto, IncomeTaxPct, dec!(12.8)));
        rules.push(rule(crypto, SocialChargesPct, dec!(18.6)));
        rules.push(rule(crypto, YearlySalesExemption, dec!(305)));
    }
    rules
}

fn input(
    id: &str,
    envelope_type: EnvelopeType,
    start: Option<NaiveDate>,
    taxable_value: Decimal,
    basis: Option<Decimal>,
) -> TaxInput {
    TaxInput {
        account_id: id.to_string(),
        envelope_type,
        holder_key: None,
        seniority_start: start,
        taxable_value,
        basis,
        euro_fund_share: None,
    }
}

fn taxes(inputs: &[TaxInput], household: Household) -> Vec<LatentTax> {
    estimate_latent_taxes(inputs, &rules(), household, today())
}

// --- PEA ---------------------------------------------------------------------

#[test]
fn pea_before_five_years_pays_the_flat_tax_and_says_what_the_milestone_changes() {
    let [tax] = taxes(
        &[input(
            "pea",
            EnvelopeType::Pea,
            Some(day(2024, 3, 15)),
            dec!(30000),
            Some(dec!(20000)),
        )],
        Household::Single,
    )
    .try_into()
    .unwrap();
    assert_eq!(tax.gain, Some(dec!(10000)));
    assert_eq!(tax.income_tax, dec!(1280.00));
    assert_eq!(tax.social_charges, dec!(1860.00));
    assert_eq!(tax.total, dec!(3140.00));
    assert_eq!(tax.milestone_reached, Some(false));
    assert!(tax.notes.contains(&TaxNote::ClosureBeforeMilestone));
    let next = tax.next_milestone.unwrap();
    assert_eq!(next.date, day(2029, 3, 15));
    assert_eq!((next.in_years, next.in_months), (2, 2));
    assert_eq!(next.decrease, dec!(1280.00));
    assert_eq!(next.tax_after, dec!(1860.00));
}

#[test]
fn pea_after_five_years_pays_only_social_charges() {
    let tax = &taxes(
        &[input(
            "pea",
            EnvelopeType::Pea,
            Some(day(2019, 1, 2)),
            dec!(30000),
            Some(dec!(20000)),
        )],
        Household::Single,
    )[0];
    assert_eq!(tax.milestone_reached, Some(true));
    assert_eq!(tax.income_tax, Decimal::ZERO);
    assert_eq!(tax.income_tax_pct, Some(dec!(0)));
    assert_eq!(tax.total, dec!(1860.00));
    assert!(tax.next_milestone.is_none());
    assert!(!tax.notes.contains(&TaxNote::ClosureBeforeMilestone));
}

#[test]
fn milestone_day_itself_counts_as_reached() {
    let tax = &taxes(
        &[input(
            "pea",
            EnvelopeType::Pea,
            Some(day(2021, 12, 19)),
            dec!(11000),
            Some(dec!(10000)),
        )],
        Household::Single,
    )[0];
    assert_eq!(tax.milestone_reached, Some(true));
    assert_eq!(tax.total, dec!(186.00));
}

#[test]
fn unknown_opening_date_is_counted_before_the_milestone() {
    let tax = &taxes(
        &[input(
            "pea",
            EnvelopeType::Pea,
            None,
            dec!(11000),
            Some(dec!(10000)),
        )],
        Household::Single,
    )[0];
    assert_eq!(tax.milestone_reached, Some(false));
    assert_eq!(tax.total, dec!(314.00));
    assert!(tax.notes.contains(&TaxNote::SeniorityUnknown));
    assert!(tax.next_milestone.is_none());
}

#[test]
fn a_loss_is_not_taxed() {
    let tax = &taxes(
        &[input(
            "pea",
            EnvelopeType::Pea,
            Some(day(2024, 1, 1)),
            dec!(9000),
            Some(dec!(10000)),
        )],
        Household::Single,
    )[0];
    assert_eq!(tax.gain, Some(dec!(-1000)));
    assert_eq!(tax.total, Decimal::ZERO);
    assert!(tax.notes.contains(&TaxNote::NoGain));
    // Nothing to lower at the milestone either.
    assert_eq!(tax.next_milestone.as_ref().unwrap().decrease, Decimal::ZERO);
}

#[test]
fn unknown_basis_computes_nothing() {
    let tax = &taxes(
        &[input(
            "pea",
            EnvelopeType::Pea,
            Some(day(2024, 1, 1)),
            dec!(9000),
            None,
        )],
        Household::Single,
    )[0];
    assert_eq!(tax.gain, None);
    assert_eq!(tax.total, Decimal::ZERO);
    assert!(tax.notes.contains(&TaxNote::BasisUnknown));
    assert!(tax.next_milestone.is_none());
}

// --- Assurance-vie -----------------------------------------------------------

#[test]
fn assurance_vie_after_eight_years_takes_the_allowance_then_the_reduced_rate() {
    let tax = &taxes(
        &[input(
            "av",
            EnvelopeType::AssuranceVie,
            Some(day(2015, 1, 10)),
            dec!(60000),
            Some(dec!(50000)),
        )],
        Household::Single,
    )[0];
    assert_eq!(tax.allowance_used, Some(dec!(4600)));
    assert_eq!(tax.reduced_rate_share, Some(dec!(1)));
    // (10 000 - 4 600) x 7,5 %
    assert_eq!(tax.income_tax, dec!(405.00));
    // Social charges on the whole gain: the allowance is for income tax only.
    assert_eq!(tax.social_charges, dec!(1720.00));
    assert_eq!(tax.total, dec!(2125.00));
    // No fonds euros in it: nothing was charged year by year.
    assert!(!tax.notes.contains(&TaxNote::FondsEurosChargedYearly));
}

#[test]
fn assurance_vie_leaves_out_the_social_charges_already_taken_on_the_fonds_euros() {
    let tax = &taxes(
        &[TaxInput {
            euro_fund_share: Some(dec!(0.4)),
            ..input(
                "av",
                EnvelopeType::AssuranceVie,
                Some(day(2015, 1, 10)),
                dec!(60000),
                Some(dec!(50000)),
            )
        }],
        Household::Single,
    )[0];
    // 60 % of the 10 000 gain is on units of account: 6 000 x 17,2 %.
    assert_eq!(tax.social_charges, dec!(1032.00));
    assert_eq!(tax.income_tax, dec!(405.00));
    assert!(tax.notes.contains(&TaxNote::FondsEurosChargedYearly));
}

#[test]
fn in_a_couple_contracts_without_holder_are_not_merged_under_one_ceiling() {
    let contract = |id: &str| {
        input(
            id,
            EnvelopeType::AssuranceVie,
            Some(day(2012, 5, 1)),
            dec!(120000),
            Some(dec!(100000)),
        )
    };
    let result = taxes(&[contract("av1"), contract("av2")], Household::Couple);
    for tax in &result {
        // 100 000 of premiums each, under 150 000: all at the reduced rate.
        assert_eq!(tax.reduced_rate_share, Some(dec!(1)));
        assert!(!tax.notes.contains(&TaxNote::PremiumsAboveReducedCeiling));
        assert!(tax.notes.contains(&TaxNote::HolderUnknown));
    }
    // One person: both contracts are theirs, over the ceiling together.
    let single = taxes(&[contract("av1"), contract("av2")], Household::Single);
    assert_eq!(single[0].reduced_rate_share, Some(dec!(0.75)));
    assert!(!single[0].notes.contains(&TaxNote::HolderUnknown));
}

#[test]
fn losses_on_a_compte_titres_offset_the_gains_on_the_others() {
    let result = taxes(
        &[
            input(
                "gain",
                EnvelopeType::Cto,
                None,
                dec!(11000),
                Some(dec!(10000)),
            ),
            input(
                "loss",
                EnvelopeType::Cto,
                None,
                dec!(4400),
                Some(dec!(5000)),
            ),
            input(
                "other",
                EnvelopeType::Cto,
                None,
                dec!(1300),
                Some(dec!(1000)),
            ),
        ],
        Household::Single,
    );
    // 1 000 + 300 - 600 = 700 net, shared 1 000 / 300 between the gains.
    assert_eq!(result[0].income_tax, dec!(68.92)); // 538,46 x 12,8 %
    assert_eq!(result[0].social_charges, dec!(100.15)); // 538,46 x 18,6 %
    assert_eq!(result[1].total, Decimal::ZERO);
    assert_eq!(result[2].income_tax, dec!(20.68)); // 161,54 x 12,8 %
    let total: Decimal = result.iter().map(|t| t.total).sum();
    // 700 x 31,4 %, give or take the cents of the shares.
    assert!((total - dec!(219.80)).abs() <= dec!(0.02), "{total}");
    assert!(result[0].notes.contains(&TaxNote::LossesOffset));
    // The gain shown stays the account's own.
    assert_eq!(result[0].gain, Some(dec!(1000.00)));
}

#[test]
fn crypto_losses_offset_crypto_gains_but_not_the_compte_titres() {
    let result = taxes(
        &[
            input(
                "wallet",
                EnvelopeType::CryptoWallet,
                None,
                dec!(3000),
                Some(dec!(1000)),
            ),
            input(
                "platform",
                EnvelopeType::CryptoPlatform,
                None,
                dec!(500),
                Some(dec!(3000)),
            ),
            input("cto", EnvelopeType::Cto, None, dec!(2000), Some(dec!(1000))),
        ],
        Household::Single,
    );
    // Crypto: 2 000 - 2 500 = a net loss, nothing to pay.
    assert_eq!(result[0].total, Decimal::ZERO);
    assert_eq!(result[1].total, Decimal::ZERO);
    // The compte-titres keeps its 1 000 gain: 314.
    assert_eq!(result[2].total, dec!(314.00));
}

#[test]
fn the_couple_allowance_is_shared_between_contracts_in_proportion_to_their_gains() {
    let result = taxes(
        &[
            input(
                "av1",
                EnvelopeType::AssuranceVie,
                Some(day(2012, 5, 1)),
                dec!(56000),
                Some(dec!(50000)),
            ),
            input(
                "av2",
                EnvelopeType::AssuranceVie,
                Some(day(2016, 5, 1)),
                dec!(44000),
                Some(dec!(40000)),
            ),
        ],
        Household::Couple,
    );
    assert_eq!(result[0].allowance_used, Some(dec!(5520)));
    assert_eq!(result[1].allowance_used, Some(dec!(3680)));
    assert_eq!(result[0].income_tax, dec!(36.00));
    assert_eq!(result[1].income_tax, dec!(24.00));
    assert!(result[0].notes.contains(&TaxNote::AllowanceShared));
    // The single allowance is smaller: more tax.
    let single = taxes(
        &[
            input(
                "av1",
                EnvelopeType::AssuranceVie,
                Some(day(2012, 5, 1)),
                dec!(56000),
                Some(dec!(50000)),
            ),
            input(
                "av2",
                EnvelopeType::AssuranceVie,
                Some(day(2016, 5, 1)),
                dec!(44000),
                Some(dec!(40000)),
            ),
        ],
        Household::Single,
    );
    assert_eq!(single[0].allowance_used, Some(dec!(2760)));
    // (6 000 - 2 760) x 7,5 % = 243
    assert_eq!(single[0].income_tax, dec!(243.00));
}

#[test]
fn the_allowance_covering_the_whole_gain_leaves_only_social_charges() {
    let tax = &taxes(
        &[input(
            "av",
            EnvelopeType::AssuranceVie,
            Some(day(2010, 1, 1)),
            dec!(13000),
            Some(dec!(10000)),
        )],
        Household::Single,
    )[0];
    assert_eq!(tax.allowance_used, Some(dec!(3000)));
    assert_eq!(tax.income_tax, Decimal::ZERO);
    assert_eq!(tax.total, dec!(516.00));
}

#[test]
fn premiums_beyond_the_ceiling_take_the_full_rate_on_their_share_of_the_gain() {
    let mut old = input(
        "av-old",
        EnvelopeType::AssuranceVie,
        Some(day(2014, 2, 1)),
        dec!(220000),
        Some(dec!(200000)),
    );
    old.holder_key = Some("a".into());
    // A younger contract of the same person counts in the premiums.
    let mut young = input(
        "av-young",
        EnvelopeType::AssuranceVie,
        Some(day(2022, 2, 1)),
        dec!(100000),
        Some(dec!(100000)),
    );
    young.holder_key = Some("a".into());
    let result = taxes(&[old, young], Household::Single);
    assert_eq!(result[0].reduced_rate_share, Some(dec!(0.5)));
    assert!(result[0]
        .notes
        .contains(&TaxNote::PremiumsAboveReducedCeiling));
    // 10 000 at the reduced rate, less the allowance: 5 400 x 7,5 % = 405;
    // 10 000 at 12,8 % = 1 280.
    assert_eq!(result[0].income_tax, dec!(1685.00));
    assert_eq!(result[0].social_charges, dec!(3440.00));
}

#[test]
fn each_holder_has_their_own_premiums_ceiling() {
    let mut a = input(
        "av-a",
        EnvelopeType::AssuranceVie,
        Some(day(2014, 2, 1)),
        dec!(110000),
        Some(dec!(100000)),
    );
    a.holder_key = Some("a".into());
    let mut b = input(
        "av-b",
        EnvelopeType::AssuranceVie,
        Some(day(2014, 2, 1)),
        dec!(110000),
        Some(dec!(100000)),
    );
    b.holder_key = Some("b".into());
    let result = taxes(&[a, b], Household::Couple);
    assert_eq!(result[0].reduced_rate_share, Some(dec!(1)));
    assert_eq!(result[1].reduced_rate_share, Some(dec!(1)));
    // 9 200 shared equally: (10 000 - 4 600) x 7,5 % each.
    assert_eq!(result[0].income_tax, dec!(405.00));
    assert_eq!(result[1].income_tax, dec!(405.00));
}

#[test]
fn assurance_vie_before_eight_years_shows_what_the_milestone_saves() {
    let tax = &taxes(
        &[input(
            "av",
            EnvelopeType::AssuranceVie,
            Some(day(2020, 6, 1)),
            dec!(60000),
            Some(dec!(50000)),
        )],
        Household::Single,
    )[0];
    assert_eq!(tax.income_tax, dec!(1280.00));
    assert_eq!(tax.social_charges, dec!(1720.00));
    assert_eq!(tax.allowance_used, None);
    let next = tax.next_milestone.as_ref().unwrap();
    assert_eq!(next.date, day(2028, 6, 1));
    assert_eq!((next.in_years, next.in_months), (1, 5));
    assert_eq!(next.tax_after, dec!(2125.00));
    assert_eq!(next.decrease, dec!(875.00));
}

#[test]
fn a_milestone_reached_takes_part_of_the_allowance_from_the_others() {
    // An old contract uses the whole allowance today; the young one reaching
    // 8 years would take a share of it: the household saves less than the
    // young contract alone suggests.
    let result = taxes(
        &[
            input(
                "av-old",
                EnvelopeType::AssuranceVie,
                Some(day(2010, 1, 1)),
                dec!(14600),
                Some(dec!(10000)),
            ),
            input(
                "av-young",
                EnvelopeType::AssuranceVie,
                Some(day(2020, 1, 1)),
                dec!(14600),
                Some(dec!(10000)),
            ),
        ],
        Household::Single,
    );
    // Now: old 0 income tax (4 600 allowance on 4 600), young 12,8 % x 4 600.
    assert_eq!(result[0].income_tax, Decimal::ZERO);
    assert_eq!(result[1].income_tax, dec!(588.80));
    // Then: 2 300 allowance each, 2 300 x 7,5 % each = 345 in all.
    let next = result[1].next_milestone.as_ref().unwrap();
    assert_eq!(next.tax_after, dec!(172.50) + dec!(791.20));
    assert_eq!(next.decrease, dec!(588.80) - dec!(345.00));
}

// --- Other envelopes ---------------------------------------------------------

#[test]
fn livrets_are_exempt() {
    let tax = &taxes(
        &[input(
            "la",
            EnvelopeType::LivretA,
            Some(day(2010, 1, 1)),
            dec!(23500),
            Some(dec!(22000)),
        )],
        Household::Single,
    )[0];
    assert_eq!(tax.regime, TaxRegime::GainOnWithdrawal);
    assert_eq!(tax.total, Decimal::ZERO);
    assert!(tax.notes.contains(&TaxNote::Exempt));
}

#[test]
fn a_compte_titres_is_taxed_on_its_unrealised_gain() {
    let tax = &taxes(
        &[input(
            "cto",
            EnvelopeType::Cto,
            None,
            dec!(15000),
            Some(dec!(10000)),
        )],
        Household::Single,
    )[0];
    assert_eq!(tax.regime, TaxRegime::UnrealizedGains);
    assert_eq!(tax.income_tax, dec!(640.00));
    assert_eq!(tax.social_charges, dec!(930.00));
    assert_eq!(tax.total, dec!(1570.00));
    assert!(tax.notes.contains(&TaxNote::OnlyUnrealizedLeft));
    assert!(tax.next_milestone.is_none());
    assert_eq!(tax.milestone_reached, None);
}

#[test]
fn crypto_sales_within_the_yearly_exemption_are_not_taxed() {
    let small = taxes(
        &[
            input(
                "w",
                EnvelopeType::CryptoWallet,
                None,
                dec!(200),
                Some(dec!(50)),
            ),
            input(
                "p",
                EnvelopeType::CryptoPlatform,
                None,
                dec!(105),
                Some(dec!(50)),
            ),
        ],
        Household::Single,
    );
    assert!(small
        .iter()
        .all(|tax| tax.total.is_zero() && tax.notes.contains(&TaxNote::WithinSalesExemption)));
    // One euro more and both are taxed from the first euro.
    let above = taxes(
        &[
            input(
                "w",
                EnvelopeType::CryptoWallet,
                None,
                dec!(200),
                Some(dec!(50)),
            ),
            input(
                "p",
                EnvelopeType::CryptoPlatform,
                None,
                dec!(106),
                Some(dec!(50)),
            ),
        ],
        Household::Single,
    );
    assert_eq!(above[0].total, dec!(47.10));
    assert_eq!(above[1].total, dec!(17.59));
}

#[test]
fn pel_interest_is_taxed_each_year_and_per_is_not_computed() {
    let result = taxes(
        &[
            input(
                "pel",
                EnvelopeType::Pel,
                Some(day(2019, 1, 1)),
                dec!(20000),
                Some(dec!(18000)),
            ),
            input(
                "per",
                EnvelopeType::Per,
                Some(day(2019, 1, 1)),
                dec!(20000),
                Some(dec!(18000)),
            ),
            input(
                "cc",
                EnvelopeType::CompteCourant,
                None,
                dec!(2000),
                Some(dec!(2000)),
            ),
        ],
        Household::Single,
    );
    assert_eq!(result[0].regime, TaxRegime::TaxedEachYear);
    assert_eq!(result[0].total, Decimal::ZERO);
    assert_eq!(result[0].income_tax_pct, Some(dec!(12.8)));
    assert!(result[0].notes.contains(&TaxNote::TaxedEachYear));
    assert_eq!(result[1].regime, TaxRegime::AtExitNotComputed);
    assert_eq!(result[1].gain, None);
    assert!(result[1].notes.contains(&TaxNote::AtExitNotComputed));
    assert_eq!(result[2].regime, TaxRegime::NotApplicable);
    assert!(result[2].notes.is_empty());
}

#[test]
fn missing_rules_compute_nothing() {
    let tax = &estimate_latent_taxes(
        &[input(
            "cto",
            EnvelopeType::Cto,
            None,
            dec!(15000),
            Some(dec!(10000)),
        )],
        &[],
        Household::Single,
        today(),
    )[0];
    assert_eq!(tax.total, Decimal::ZERO);
    assert!(tax.notes.contains(&TaxNote::RulesMissing));
}

// --- Rules -------------------------------------------------------------------

#[test]
fn tax_rates_follow_the_rule_dates() {
    let mut rules = rules();
    rules.push(EnvelopeRule {
        effective_from: day(2018, 1, 1),
        source_url: Some("https://example.org/2018".into()),
        ..rule(
            EnvelopeType::Pea,
            EnvelopeRuleKind::SocialChargesPct,
            dec!(17.2),
        )
    });
    let on = |date| TaxRates::in_force(&rules, EnvelopeType::Pea, date);
    assert_eq!(on(day(2025, 6, 1)).social_charges_pct, Some(dec!(17.2)));
    assert_eq!(on(day(2026, 6, 1)).social_charges_pct, Some(dec!(18.6)));
    // Before the first date, the earliest rule applies.
    assert_eq!(on(day(2010, 1, 1)).social_charges_pct, Some(dec!(17.2)));
    // The 12,8 % has only a 2026 rule, which applies before it too.
    assert_eq!(on(day(2010, 1, 1)).income_tax_pct, Some(dec!(12.8)));
    let rates = on(day(2026, 6, 1));
    assert_eq!(rates.milestone_years, Some(5));
    assert_eq!(rates.effective_from, Some(day(2026, 1, 1)));
    assert_eq!(rates.source_urls.len(), 1);
}

#[test]
fn tax_rules_take_zero_percent_but_not_more_than_a_hundred() {
    let zero = rule(
        EnvelopeType::LivretA,
        EnvelopeRuleKind::IncomeTaxPct,
        dec!(0),
    );
    assert!(zero.validate().is_ok());
    let over = rule(
        EnvelopeType::Cto,
        EnvelopeRuleKind::SocialChargesPct,
        dec!(100.1),
    );
    assert!(over.validate().is_err());
    let negative = rule(EnvelopeType::Cto, EnvelopeRuleKind::IncomeTaxPct, dec!(-1));
    assert!(negative.validate().is_err());
    // Amounts still need to be positive.
    let allowance = rule(
        EnvelopeType::AssuranceVie,
        EnvelopeRuleKind::YearlyAllowanceSingle,
        dec!(0),
    );
    assert!(allowance.validate().is_err());
    // A PER takes no tax rule: it is explained, not computed.
    let per = rule(
        EnvelopeType::Per,
        EnvelopeRuleKind::IncomeTaxPct,
        dec!(12.8),
    );
    assert!(per.validate().is_err());
    let pea_allowance = rule(
        EnvelopeType::Pea,
        EnvelopeRuleKind::YearlyAllowanceSingle,
        dec!(4600),
    );
    assert!(pea_allowance.validate().is_err());
    for kind in EnvelopeRuleKind::ALL {
        assert_eq!(EnvelopeRuleKind::from_code(kind.as_str()).unwrap(), *kind);
    }
}

#[test]
fn household_codes_round_trip() {
    for household in [Household::Single, Household::Couple] {
        assert_eq!(Household::from_code(household.as_str()), Some(household));
    }
    assert_eq!(Household::from_code("other"), None);
}

// --- Fees --------------------------------------------------------------------

#[test]
fn projection_compounds_the_return_and_takes_the_fees_each_year() {
    assert_eq!(
        project(dec!(10000), dec!(5), Decimal::ZERO, Decimal::ZERO, 1),
        dec!(10500)
    );
    assert_eq!(
        project(dec!(10000), dec!(5), dec!(1), Decimal::ZERO, 2),
        dec!(10805.6025)
    );
    assert_eq!(
        project(dec!(10000), dec!(5), Decimal::ZERO, dec!(20), 2),
        dec!(10984)
    );
    assert_eq!(
        project(dec!(10000), dec!(5), Decimal::ZERO, Decimal::ZERO, 20).round_dp(2),
        dec!(26532.98)
    );
    // Fixed fees never take the value below zero.
    assert_eq!(
        project(dec!(10), dec!(0), Decimal::ZERO, dec!(50), 3),
        Decimal::ZERO
    );
}

#[test]
fn fees_add_fund_charges_management_and_custody() {
    let estimate = estimate_fees(
        &FeeInput {
            value: dec!(20000),
            positions: vec![
                FundPosition {
                    asset_id: "fund-a".into(),
                    name: Some("Fund A".into()),
                    symbol: Some("FA".into()),
                    value: dec!(10000),
                    ongoing_charges_pct: Some(dec!(0.2)),
                    source: Some(ChargesSource::Provider),
                },
                FundPosition {
                    asset_id: "fund-b".into(),
                    name: None,
                    symbol: None,
                    value: dec!(5000),
                    ongoing_charges_pct: None,
                    source: None,
                },
            ],
            fees: EnvelopeFees {
                management_fee_pct: Some(dec!(0.5)),
                deposit_fee_pct: Some(dec!(2)),
                custody_fee_amount: Some(dec!(20)),
                ..Default::default()
            },
            custody_fee_amount: Some(dec!(20)),
            versements_last_year: Some(dec!(3000)),
        },
        dec!(5),
    );
    assert_eq!(estimate.fund_charges, dec!(20.00));
    assert_eq!(estimate.management, dec!(100.00));
    assert_eq!(estimate.custody, dec!(20.00));
    assert_eq!(estimate.yearly_total, dec!(140.00));
    assert_eq!(estimate.effective_rate_pct, Some(dec!(0.700)));
    assert_eq!(estimate.deposit_fees_last_year, Some(dec!(60.00)));
    assert_eq!(estimate.positions_unknown_count, 1);
    assert_eq!(estimate.positions_unknown_value, dec!(5000.00));
    assert!(estimate.notes.contains(&FeeNote::ChargesUnknownForSome));
    assert!(estimate.notes.contains(&FeeNote::DepositFeesNotProjected));
    assert_eq!(
        estimate
            .projections
            .iter()
            .map(|p| p.years)
            .collect::<Vec<_>>(),
        vec![10, 20, 30]
    );
    let twenty = &estimate.projections[1];
    // 0,6 % of proportional fees and 20 a year.
    let expected = project(dec!(20000), dec!(5), dec!(0.6), dec!(20), 20).round_dp(2);
    assert_eq!(twenty.with_fees, expected);
    assert_eq!(twenty.without_fees, dec!(53065.95));
    assert_eq!(twenty.cost, twenty.without_fees - twenty.with_fees);
    assert!(twenty.cost > dec!(5000));
}

#[test]
fn no_fee_no_cost() {
    let estimate = estimate_fees(
        &FeeInput {
            value: dec!(1000),
            positions: vec![],
            fees: EnvelopeFees::default(),
            custody_fee_amount: None,
            versements_last_year: None,
        },
        dec!(5),
    );
    assert_eq!(estimate.yearly_total, Decimal::ZERO);
    assert!(estimate.projections.iter().all(|p| p.cost.is_zero()));
    assert!(estimate.notes.contains(&FeeNote::NoEnvelopeFees));
    assert_eq!(estimate.deposit_fees_last_year, None);
}

#[test]
fn ongoing_charges_prefer_the_entered_value() {
    let both = AssetOngoingCharges::new("a".into(), Some(dec!(0.3)), Some(dec!(0.2)));
    assert_eq!(both.effective_pct, Some(dec!(0.3)));
    assert_eq!(both.source, Some(ChargesSource::User));
    let provider = AssetOngoingCharges::new("a".into(), None, Some(dec!(0.2)));
    assert_eq!(provider.source, Some(ChargesSource::Provider));
    let none = AssetOngoingCharges::new("a".into(), None, None);
    assert_eq!(none.effective_pct, None);
}

#[test]
fn provider_expense_ratio_is_read_from_the_asset_profile() {
    let mut asset = crate::assets::Asset {
        id: "etf".into(),
        metadata: Some(serde_json::json!({ "profile": { "expenseRatio": 0.0022 } })),
        ..Default::default()
    };
    assert_eq!(provider_ongoing_charges_pct(&asset), Some(dec!(0.22)));
    asset.metadata = Some(serde_json::json!({ "profile": { "quoteType": "ETF" } }));
    assert_eq!(provider_ongoing_charges_pct(&asset), None);
    asset.metadata = Some(serde_json::json!({ "profile": { "expenseRatio": 3 } }));
    assert_eq!(provider_ongoing_charges_pct(&asset), None);
}

// --- The tab -----------------------------------------------------------------

fn account(id: &str, mode: TrackingMode) -> Account {
    Account {
        id: id.to_string(),
        name: format!("Account {id}"),
        account_type: "SECURITIES".to_string(),
        currency: "EUR".to_string(),
        is_active: true,
        tracking_mode: mode,
        ..Default::default()
    }
}

fn envelope(account_id: &str, envelope_type: EnvelopeType, opened: NaiveDate) -> AccountEnvelope {
    let mut facts = EnvelopeFacts::new(envelope_type);
    facts.opening_date = Some(opened);
    AccountEnvelope {
        account_id: account_id.to_string(),
        facts,
        created_at: Utc::now().naive_utc(),
        updated_at: Utc::now().naive_utc(),
    }
}

fn data(value: Decimal, net: Decimal, positions: Vec<FundPosition>) -> AccountFiscalData {
    AccountFiscalData {
        valued_on: today(),
        value,
        positions_value: positions.iter().map(|p| p.value).sum(),
        net_contribution: net,
        withdrawal_basis: Some(net),
        cost_basis: Some(net),
        positions,
        ..Default::default()
    }
}

fn one_account_overview(envelope_type: EnvelopeType, data: AccountFiscalData) -> AccountFiscal {
    let accounts = vec![account("a", TrackingMode::Transactions)];
    let envelopes = vec![envelope("a", envelope_type, day(2010, 1, 1))];
    let by_account = HashMap::from([("a".to_string(), data)]);
    let rules = rules();
    build_fiscal_overview(
        &FiscalInputs {
            accounts: &accounts,
            envelopes: &envelopes,
            rules: &rules,
            today: today(),
            settings: FiscalSettings::default(),
            data: &by_account,
            unconverted: &[],
            positions_unavailable: &[],
        },
        "EUR",
        &|euros| Some(euros),
    )
    .accounts
    .remove(0)
}

fn basis_day(date: NaiveDate, net: Decimal, value: Decimal) -> BasisDay {
    BasisDay {
        date,
        net_contribution: net,
        value,
    }
}

#[test]
fn a_partial_withdrawal_takes_out_only_its_capital_share() {
    let same = |amount: Decimal, _: NaiveDate| Some(amount);
    // 10 000 put in, worth 12 000, then 6 000 withdrawn: half the value.
    let days = [
        basis_day(day(2020, 1, 1), dec!(10000), dec!(10000)),
        basis_day(day(2020, 1, 2), dec!(10000), dec!(12000)),
        basis_day(day(2020, 1, 3), dec!(4000), dec!(6000)),
    ];
    assert_eq!(pro_rata_basis(&days, &same), Some(dec!(5000)));
    // A later versement adds in full.
    let mut more = days.to_vec();
    more.push(basis_day(day(2020, 1, 4), dec!(5000), dec!(7000)));
    assert_eq!(pro_rata_basis(&more, &same), Some(dec!(6000)));
    // Withdrawing more than was put in never makes the base negative.
    let gains_out = [
        basis_day(day(2020, 1, 1), dec!(1000), dec!(1000)),
        basis_day(day(2020, 1, 2), dec!(1000), dec!(3000)),
        basis_day(day(2020, 1, 3), dec!(-1000), dec!(1000)),
    ];
    // 2 000 of the 3 000 withdrawn: two thirds of the base go, 333,33 stay.
    assert_eq!(
        pro_rata_basis(&gains_out, &same).map(|basis| basis.round_dp(2)),
        Some(dec!(333.33))
    );
    // Versements converted on their day.
    let twice = |amount: Decimal, _: NaiveDate| Some(amount * dec!(2));
    assert_eq!(pro_rata_basis(&days, &twice), Some(dec!(10000)));
}

#[test]
fn the_base_is_uncertain_when_the_value_at_a_withdrawal_is_unknown() {
    let same = |amount: Decimal, _: NaiveDate| Some(amount);
    let gap = [
        basis_day(day(2020, 1, 1), dec!(10000), dec!(10000)),
        basis_day(day(2020, 3, 1), dec!(4000), dec!(6000)),
    ];
    assert_eq!(pro_rata_basis(&gap, &same), None);
    let no_rate = |_: Decimal, _: NaiveDate| None;
    assert_eq!(
        pro_rata_basis(&[basis_day(day(2020, 1, 1), dec!(10), dec!(10))], &no_rate),
        None
    );
    assert_eq!(pro_rata_basis(&[], &same), None);
}

#[test]
fn the_tax_counts_the_gain_on_the_versements_still_in_the_envelope() {
    // 10 000 in, 6 000 out when worth 12 000, now worth 6 000.
    let pea = one_account_overview(
        EnvelopeType::Pea,
        AccountFiscalData {
            withdrawal_basis: Some(dec!(5000)),
            ..data(dec!(6000), dec!(4000), vec![])
        },
    );
    let tax = pea.tax.unwrap();
    assert_eq!(tax.gain, Some(dec!(1000.00)));
    assert!(!pea.notes.contains(&FiscalNote::BasisUncertain));

    // Unknown value at a withdrawal: the net versements, never below 0, and
    // a word.
    let uncertain = one_account_overview(
        EnvelopeType::Pea,
        AccountFiscalData {
            withdrawal_basis: None,
            ..data(dec!(6000), dec!(-2000), vec![])
        },
    );
    assert_eq!(uncertain.tax.unwrap().gain, Some(dec!(6000.00)));
    assert!(uncertain.notes.contains(&FiscalNote::BasisUncertain));
}

#[test]
fn a_cost_basis_known_in_part_is_no_basis_and_says_so() {
    let cto = one_account_overview(
        EnvelopeType::Cto,
        AccountFiscalData {
            cost_basis: None,
            cost_basis_partly_unknown: true,
            ..data(dec!(5000), dec!(3000), vec![fund("f", dec!(5000), None)])
        },
    );
    let tax = cto.tax.unwrap();
    assert!(tax.notes.contains(&TaxNote::BasisUnknown));
    assert_eq!(tax.total, Decimal::ZERO);
    assert!(cto.notes.contains(&FiscalNote::BasisPartlyUnknown));
    assert!(!basis_status_known(BasisStatus::PartialUnknown, true));
    assert!(!basis_status_known(BasisStatus::Unknown, true));
    assert!(basis_status_known(BasisStatus::Complete, true));
    assert!(basis_status_known(BasisStatus::Unknown, false));
}

#[test]
fn a_foreign_currency_cost_basis_says_it_is_at_todays_rate() {
    let cto = one_account_overview(
        EnvelopeType::Cto,
        AccountFiscalData {
            foreign_currency: true,
            ..data(dec!(5000), dec!(3000), vec![fund("f", dec!(5000), None)])
        },
    );
    assert!(cto.notes.contains(&FiscalNote::ConvertedAtTodaysRate));
}

#[test]
fn fonds_euros_are_told_by_their_name() {
    assert!(is_euro_fund(Some("Fonds Euro Nouvelle Génération")));
    assert!(is_euro_fund(Some("Mon fonds en euros")));
    assert!(is_euro_fund(Some("Actif général")));
    assert!(!is_euro_fund(Some("MSCI World EUR")));
    assert!(!is_euro_fund(None));
}

fn fund(id: &str, value: Decimal, pct: Option<Decimal>) -> FundPosition {
    FundPosition {
        asset_id: id.into(),
        name: Some(id.into()),
        symbol: None,
        value,
        ongoing_charges_pct: pct,
        source: pct.map(|_| ChargesSource::User),
    }
}

#[test]
fn the_tab_adds_up_accounts_and_lists_the_heaviest_charges_first() {
    let accounts = vec![
        account("pea", TrackingMode::Transactions),
        account("livret", TrackingMode::Holdings),
        account("free", TrackingMode::Transactions),
        account("empty", TrackingMode::Transactions),
    ];
    let mut livret = envelope("livret", EnvelopeType::LivretA, day(2015, 1, 1));
    livret.facts.holder = Some(" Alex ".into());
    let envelopes = vec![
        envelope("pea", EnvelopeType::Pea, day(2024, 3, 15)),
        livret,
        envelope("empty", EnvelopeType::Cto, day(2024, 3, 15)),
    ];
    let mut by_account = HashMap::new();
    by_account.insert(
        "pea".to_string(),
        data(
            dec!(30000),
            dec!(20000),
            vec![
                fund("cheap", dec!(20000), Some(dec!(0.1))),
                fund("dear", dec!(5000), Some(dec!(1.5))),
                fund("mystery", dec!(4000), None),
            ],
        ),
    );
    by_account.insert(
        "livret".to_string(),
        data(dec!(10000), Decimal::ZERO, vec![]),
    );
    by_account.insert(
        "free".to_string(),
        data(
            dec!(1000),
            dec!(1000),
            vec![fund("x", dec!(1000), Some(dec!(0.5)))],
        ),
    );
    let rules = rules();
    let overview = build_fiscal_overview(
        &FiscalInputs {
            accounts: &accounts,
            envelopes: &envelopes,
            rules: &rules,
            today: today(),
            settings: FiscalSettings::default(),
            data: &by_account,
            unconverted: &[],
            positions_unavailable: &[],
        },
        "USD",
        &|euros| Some(euros * dec!(2)),
    );
    let by_id = |id: &str| {
        overview
            .accounts
            .iter()
            .find(|a| a.account.id == id)
            .unwrap()
    };

    let pea = by_id("pea");
    assert_eq!(pea.tax.as_ref().unwrap().total, dec!(3140.00));
    assert_eq!(pea.net_after_tax, Some(dec!(26860.00)));
    assert_eq!(pea.seniority.as_ref().unwrap().years, 2);
    // 20 + 75 = 95 a year in fund charges.
    assert_eq!(pea.fees.as_ref().unwrap().yearly_total, dec!(95.00));

    // A holdings-tracked account with no versement recorded: unknown basis.
    let livret = by_id("livret");
    assert!(livret.notes.contains(&FiscalNote::HoldingsTracked));
    assert_eq!(livret.tax.as_ref().unwrap().total, Decimal::ZERO);
    assert_eq!(livret.holder.as_deref(), Some(" Alex "));

    // No envelope: fees only.
    let free = by_id("free");
    assert!(free.envelope_type.is_none());
    assert!(free.tax.is_none());
    assert_eq!(free.fees.as_ref().unwrap().yearly_total, dec!(5.00));

    let empty = by_id("empty");
    assert!(empty.notes.contains(&FiscalNote::NoValuation));
    assert!(empty.value.is_none() && empty.tax.is_none());

    assert_eq!(overview.totals.value, dec!(41000.00));
    assert_eq!(overview.totals.latent_tax, dec!(3140.00));
    assert_eq!(overview.totals.net_after_tax, dec!(37860.00));
    assert_eq!(overview.totals.yearly_fees, dec!(100.00));
    assert_eq!(overview.totals.unknown_charges_count, 1);
    assert_eq!(overview.totals.unknown_charges_value, dec!(4000));
    assert_eq!(overview.latent_tax_base, Some(dec!(6280.00)));
    assert_eq!(overview.base_currency, "USD");
    let twenty = overview
        .totals
        .projections
        .iter()
        .find(|p| p.years == 20)
        .unwrap();
    let pea_twenty = &pea.fees.as_ref().unwrap().projections[1];
    let free_twenty = &free.fees.as_ref().unwrap().projections[1];
    assert_eq!(twenty.cost, pea_twenty.cost + free_twenty.cost);

    let order: Vec<&str> = overview
        .fee_lines
        .iter()
        .map(|line| line.position.asset_id.as_str())
        .collect();
    assert_eq!(order, vec!["dear", "cheap", "x", "mystery"]);
    assert_eq!(overview.fee_lines[0].yearly_cost, Some(dec!(75.00)));
}

#[test]
fn settings_refuse_an_absurd_return() {
    let mut settings = FiscalSettings::default();
    assert_eq!(settings.assumed_return_pct, dec!(5));
    assert!(settings.validate().is_ok());
    settings.assumed_return_pct = dec!(80);
    assert!(settings.validate().is_err());
}
