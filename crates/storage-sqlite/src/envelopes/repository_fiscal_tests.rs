use std::sync::Arc;

use rust_decimal::Decimal;
use wealthfolio_core::envelopes::{
    EnvelopeFiscalRepositoryTrait, EnvelopeRepositoryTrait, EnvelopeRuleKind, EnvelopeType,
    FiscalSettings, Household, TaxRates,
};

use super::EnvelopeRepository;
use crate::db::{write_actor::spawn_writer, DbAccess, TestDir};

fn d(value: &str) -> Decimal {
    value.parse().unwrap()
}

fn fixture() -> (TestDir, EnvelopeRepository) {
    let dir = TestDir::new();
    let access = DbAccess::plaintext(dir.path().join("test.db").to_str().unwrap());
    access.run_migrations().unwrap();
    let pool = access.create_pool().unwrap();
    let writer = spawn_writer((*pool).clone()).unwrap();
    (dir, EnvelopeRepository::new(Arc::clone(&pool), writer))
}

#[tokio::test]
async fn migration_seeds_the_2026_tax_rules_with_their_sources() {
    let (_dir, repo) = fixture();
    let rules = repo.list_rules().unwrap();
    for rule in rules.iter().filter(|r| !r.kind.is_ceiling()) {
        rule.validate().unwrap();
        assert!(
            rule.source_url
                .as_deref()
                .is_some_and(|url| url.starts_with("https://www.service-public.gouv.fr/")
                    || url.starts_with("https://www.impots.gouv.fr/")),
            "{rule:?}"
        );
    }
    let today = "2026-12-19".parse().unwrap();
    let pea = TaxRates::in_force(&rules, EnvelopeType::Pea, today);
    assert_eq!(pea.income_tax_pct, Some(d("12.8")));
    assert_eq!(pea.social_charges_pct, Some(d("18.6")));
    assert_eq!(pea.income_tax_after_milestone_pct, Some(d("0")));
    assert_eq!(pea.milestone_years, Some(5));
    let av = TaxRates::in_force(&rules, EnvelopeType::AssuranceVie, today);
    assert_eq!(av.social_charges_pct, Some(d("17.2")));
    assert_eq!(av.income_tax_after_milestone_pct, Some(d("7.5")));
    assert_eq!(av.allowance_single, Some(d("4600")));
    assert_eq!(av.allowance_couple, Some(d("9200")));
    assert_eq!(av.reduced_rate_premiums_ceiling, Some(d("150000")));
    assert!(TaxRates::in_force(&rules, EnvelopeType::LivretA, today).is_exempt());
    let crypto = TaxRates::in_force(&rules, EnvelopeType::CryptoPlatform, today);
    assert_eq!(crypto.yearly_sales_exemption, Some(d("305")));
    // A PER has no tax rule; the ceilings are still there.
    assert!(!rules.iter().any(|r| r.envelope_type == EnvelopeType::Per));
    assert!(rules.iter().any(
        |r| r.envelope_type == EnvelopeType::Pea && r.kind == EnvelopeRuleKind::DepositCeiling
    ));
}

#[tokio::test]
async fn ongoing_charges_are_entered_changed_and_removed() {
    let (_dir, repo) = fixture();
    assert_eq!(repo.get_ongoing_charges("etf").unwrap(), None);
    repo.set_ongoing_charges("etf", Some(d("0.20")))
        .await
        .unwrap();
    repo.set_ongoing_charges("fund", Some(d("1.8")))
        .await
        .unwrap();
    repo.set_ongoing_charges("etf", Some(d("0.07")))
        .await
        .unwrap();
    assert_eq!(repo.get_ongoing_charges("etf").unwrap(), Some(d("0.07")));
    assert_eq!(
        repo.list_ongoing_charges().unwrap(),
        vec![
            ("etf".to_string(), d("0.07")),
            ("fund".to_string(), d("1.8"))
        ]
    );
    repo.set_ongoing_charges("etf", None).await.unwrap();
    assert_eq!(repo.get_ongoing_charges("etf").unwrap(), None);
    assert_eq!(repo.list_ongoing_charges().unwrap().len(), 1);
}

#[tokio::test]
async fn fiscal_settings_default_then_persist() {
    let (_dir, repo) = fixture();
    assert_eq!(
        repo.get_fiscal_settings().unwrap(),
        FiscalSettings::default()
    );
    let settings = FiscalSettings {
        household: Household::Couple,
        assumed_return_pct: d("3.5"),
    };
    repo.save_fiscal_settings(settings.clone()).await.unwrap();
    assert_eq!(repo.get_fiscal_settings().unwrap(), settings);
    let again = FiscalSettings {
        household: Household::Single,
        assumed_return_pct: d("6"),
    };
    repo.save_fiscal_settings(again.clone()).await.unwrap();
    assert_eq!(repo.get_fiscal_settings().unwrap(), again);
}
