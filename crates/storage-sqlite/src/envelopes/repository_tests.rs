use std::sync::Arc;

use chrono::NaiveDate;
use rust_decimal::Decimal;
use wealthfolio_core::envelopes::{
    DepositsBaseline, EnvelopeFacts, EnvelopeRepositoryTrait, EnvelopeRuleInput, EnvelopeRuleKind,
    EnvelopeRuleSet, EnvelopeType,
};

use super::EnvelopeRepository;
use crate::db::{write_actor::spawn_writer, DbAccess, TestDir};

fn day(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

fn d(value: &str) -> Decimal {
    value.parse().unwrap()
}

fn fixture() -> (TestDir, DbAccess, EnvelopeRepository) {
    let dir = TestDir::new();
    let access = DbAccess::plaintext(dir.path().join("test.db").to_str().unwrap());
    access.run_migrations().unwrap();
    let conn = access.connect_rusqlite().unwrap();
    conn.execute_batch(
        "INSERT INTO accounts(id,name,currency) VALUES ('pea','PEA','EUR'),('av','AV','EUR');",
    )
    .unwrap();
    let pool = access.create_pool().unwrap();
    let writer = spawn_writer((*pool).clone()).unwrap();
    let repo = EnvelopeRepository::new(Arc::clone(&pool), writer);
    (dir, access, repo)
}

fn full_facts() -> EnvelopeFacts {
    let mut facts = EnvelopeFacts::new(EnvelopeType::AssuranceVie);
    facts.opening_date = Some(day(2016, 2, 29));
    facts.first_deposit_date = Some(day(2016, 3, 15));
    facts.holder = Some("Moi".to_string());
    facts.fees.management_fee_pct = Some(d("0.60"));
    facts.fees.deposit_fee_pct = Some(d("0"));
    facts.fees.arbitration_fee_amount = Some(d("15"));
    facts.deposits_baseline = Some(DepositsBaseline {
        amount: d("12345.67"),
        as_of: day(2020, 12, 31),
    });
    facts
}

#[tokio::test]
async fn migration_seeds_the_rules_and_drops_contribution_limits() {
    let (_dir, access, repo) = fixture();
    let rules = repo.list_rules().unwrap();
    let value = |envelope_type, kind| {
        rules
            .iter()
            .find(|r| r.envelope_type == envelope_type && r.kind == kind)
            .map(|r| r.value)
    };
    assert_eq!(
        value(EnvelopeType::Pea, EnvelopeRuleKind::DepositCeiling),
        Some(d("150000"))
    );
    assert_eq!(
        value(
            EnvelopeType::PeaPme,
            EnvelopeRuleKind::CombinedDepositCeiling
        ),
        Some(d("225000"))
    );
    assert_eq!(
        value(EnvelopeType::LivretA, EnvelopeRuleKind::BalanceCeiling),
        Some(d("22950"))
    );
    assert_eq!(
        value(EnvelopeType::Ldds, EnvelopeRuleKind::BalanceCeiling),
        Some(d("12000"))
    );
    assert_eq!(
        value(EnvelopeType::Lep, EnvelopeRuleKind::BalanceCeiling),
        Some(d("10000"))
    );
    assert_eq!(
        value(EnvelopeType::LivretJeune, EnvelopeRuleKind::BalanceCeiling),
        Some(d("1600"))
    );
    assert_eq!(
        value(EnvelopeType::Cel, EnvelopeRuleKind::BalanceCeiling),
        Some(d("15300"))
    );
    assert_eq!(
        value(EnvelopeType::Pel, EnvelopeRuleKind::DepositCeiling),
        Some(d("61200"))
    );
    assert_eq!(
        value(EnvelopeType::AssuranceVie, EnvelopeRuleKind::MilestoneYears),
        Some(d("8"))
    );
    // Prélèvements sociaux 2026: 18,6 % in general, 17,2 % for the
    // assurance-vie, the PEL and the CEL (service-public F2329).
    for (envelope_type, pct) in [
        (EnvelopeType::Pea, "18.6"),
        (EnvelopeType::Cto, "18.6"),
        (EnvelopeType::AssuranceVie, "17.2"),
        (EnvelopeType::Pel, "17.2"),
        (EnvelopeType::Cel, "17.2"),
    ] {
        assert_eq!(
            value(envelope_type, EnvelopeRuleKind::SocialChargesPct),
            Some(d(pct)),
            "{envelope_type:?}"
        );
    }
    // Ceilings and milestones; the tax rules seeded later are checked with them.
    assert!(rules
        .iter()
        .filter(|r| r.kind.is_ceiling() || r.kind == EnvelopeRuleKind::MilestoneYears)
        .all(|r| r
            .source_url
            .as_deref()
            .is_some_and(|url| url.starts_with("https://www.service-public.gouv.fr/"))));
    let conn = access.connect_rusqlite().unwrap();
    let limits: i64 = conn
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE name='contribution_limits'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(limits, 0);
}

#[test]
fn reverting_the_migration_brings_contribution_limits_back_with_their_sync_state() {
    use diesel_migrations::MigrationHarness;
    let dir = TestDir::new();
    let access = DbAccess::plaintext(dir.path().join("test.db").to_str().unwrap());
    access.run_migrations().unwrap();
    let mut conn = access.connect().unwrap();
    // Later migrations go first, down to this one.
    loop {
        let reverted = conn
            .revert_last_migration(crate::db::MIGRATIONS)
            .unwrap()
            .to_string()
            .replace('-', "");
        if reverted == "20261219000020" {
            break;
        }
    }
    let conn = access.connect_rusqlite().unwrap();
    let count = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(
        count("SELECT count(*) FROM sqlite_master WHERE name='contribution_limits'"),
        1
    );
    assert_eq!(
        count("SELECT count(*) FROM sqlite_master WHERE name='account_envelopes'"),
        0
    );
    assert_eq!(
        count(
            "SELECT count(*) FROM sync_table_state \
             WHERE table_name = 'contribution_limits' AND enabled = 1"
        ),
        1
    );
}

#[tokio::test]
async fn envelopes_round_trip_every_fact() {
    let (_dir, _access, repo) = fixture();
    assert!(repo.get_envelope("av").unwrap().is_none());
    let saved = repo.upsert_envelope("av", full_facts()).await.unwrap();
    assert_eq!(saved.facts, full_facts());
    let read = repo.get_envelope("av").unwrap().unwrap();
    assert_eq!(read.facts, full_facts());
    assert_eq!(repo.list_envelopes().unwrap().len(), 1);

    // An edit clears what was left out and keeps the creation time.
    let edited = repo
        .upsert_envelope("av", EnvelopeFacts::new(EnvelopeType::Per))
        .await
        .unwrap();
    assert_eq!(edited.facts, EnvelopeFacts::new(EnvelopeType::Per));
    assert_eq!(edited.created_at, saved.created_at);

    repo.delete_envelope("av").await.unwrap();
    assert!(repo.get_envelope("av").unwrap().is_none());
}

#[tokio::test]
async fn reviewed_replacement_refuses_a_change_made_since_review() {
    let (_dir, _access, repo) = fixture();
    let first = EnvelopeFacts::new(EnvelopeType::Pea);
    repo.replace_envelope("pea", None, Some(first.clone()))
        .await
        .unwrap();
    // Reviewed against "no envelope", but one exists now.
    let stale = repo
        .replace_envelope("pea", None, Some(EnvelopeFacts::new(EnvelopeType::Cto)))
        .await;
    assert!(stale.is_err());
    assert_eq!(
        repo.get_envelope("pea")
            .unwrap()
            .unwrap()
            .facts
            .envelope_type,
        EnvelopeType::Pea
    );
    // Reviewed against the stored facts: removed.
    assert!(repo
        .replace_envelope("pea", Some(first), None)
        .await
        .unwrap()
        .is_none());
    assert!(repo.get_envelope("pea").unwrap().is_none());
}

#[tokio::test]
async fn a_rule_set_replaces_only_the_rules_of_its_date() {
    let (_dir, _access, repo) = fixture();
    let seeded = repo.list_rules().unwrap().len();
    repo.replace_rule_set(EnvelopeRuleSet {
        effective_from: day(2027, 2, 1),
        rules: vec![EnvelopeRuleInput {
            envelope_type: EnvelopeType::LivretA,
            kind: EnvelopeRuleKind::BalanceCeiling,
            value: d("27000"),
            source_url: Some("  ".to_string()),
        }],
    })
    .await
    .unwrap();
    let rules = repo.list_rules().unwrap();
    assert_eq!(rules.len(), seeded + 1);
    let new = rules.last().unwrap();
    assert_eq!(new.effective_from, day(2027, 2, 1));
    assert_eq!(new.source_url, None, "a blank link is no link");

    repo.delete_rule_set(day(2027, 2, 1)).await.unwrap();
    assert_eq!(repo.list_rules().unwrap().len(), seeded);
}
