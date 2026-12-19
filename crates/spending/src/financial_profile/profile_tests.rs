use rust_decimal::Decimal;
use serde_json::json;
use wealthfolio_core::portfolio::allocation::{
    CategoryAllocation, PortfolioAllocations, TaxonomyAllocation,
};
use wealthfolio_core::portfolio::holdings::{Holding, HoldingsScope};

use super::*;

fn category(id: &str, value: i64) -> CategoryAllocation {
    CategoryAllocation {
        category_id: id.to_string(),
        category_name: id.to_string(),
        color: "#000000".to_string(),
        value: Decimal::from(value),
        percentage: Decimal::ZERO,
        children: vec![],
        is_residual: false,
    }
}

#[test]
fn allocation_keeps_crypto_apart_and_groups_the_rest() {
    let mut classes = TaxonomyAllocation::empty("asset_classes", "Asset Classes", "#000");
    classes.categories = vec![
        category("EQUITY", 6_000),
        category("CASH", 2_000),
        category("DIGITAL_ASSETS", 1_000),
        category("COMMODITIES", 300),
        category("__UNKNOWN__", 200),
        category("REAL_ESTATE", 500),
        category("FIXED_INCOME", 0),
    ];
    let summary = allocation_summary(&classes).unwrap();
    assert_eq!(summary.total_value, 10_000.0);
    let groups: Vec<_> = summary
        .shares
        .iter()
        .map(|share| (share.group, share.share))
        .collect();
    assert_eq!(
        groups,
        [
            (AllocationGroup::Equity, 0.6),
            (AllocationGroup::Cash, 0.2),
            (AllocationGroup::Crypto, 0.1),
            (AllocationGroup::RealEstate, 0.05),
            (AllocationGroup::Other, 0.05),
        ]
    );
    // Nothing held: no line rather than a line of zeros.
    let empty = TaxonomyAllocation::empty("asset_classes", "Asset Classes", "#000");
    assert_eq!(allocation_summary(&empty), None);
}

fn holding(id: &str, asset: Option<&str>, value: f64, kind: &str) -> Holding {
    serde_json::from_value(json!({
        "id": id,
        "accountId": "account",
        "holdingType": kind,
        "instrument": asset.map(|asset| json!({
            "id": asset,
            "symbol": asset,
            "currency": "EUR",
            "pricingMode": "MARKET",
        })),
        "quantity": "1",
        "contractMultiplier": "1",
        "localCurrency": "EUR",
        "baseCurrency": "EUR",
        "marketValue": { "local": value.to_string(), "base": value.to_string() },
        "asOfDate": "2026-12-19",
    }))
    .unwrap()
}

#[test]
fn ten_equal_lines_count_as_ten() {
    let holdings: Vec<_> = (0..10)
        .map(|i| {
            holding(
                &format!("h{i}"),
                Some(&format!("A{i}")),
                1_000.0,
                "security",
            )
        })
        .collect();
    let score = line_concentration(&holdings).unwrap();
    assert_eq!(score.lines, 10);
    assert!((score.effective_lines - 10.0).abs() < 1e-9);
    assert!((score.top_ten_share - 1.0).abs() < 1e-9);
}

#[test]
fn concentration_merges_accounts_and_leaves_out_cash_and_short_lines() {
    let holdings = vec![
        holding("a1", Some("A"), 600.0, "security"),
        holding("a2", Some("A"), 300.0, "security"),
        holding("b", Some("B"), 100.0, "security"),
        holding("cash", None, 50_000.0, "cash"),
    ];
    let score = line_concentration(&holdings).unwrap();
    assert_eq!(score.lines, 2);
    // Shares 0.9 and 0.1: 1 / (0.81 + 0.01).
    assert!(
        (score.effective_lines - 1.0 / 0.82).abs() < 1e-9,
        "{score:?}"
    );

    let mut house = holding("house", Some("PROP"), 400_000.0, "alternativeAsset");
    house.asset_kind = Some(wealthfolio_core::assets::AssetKind::Property);
    let with_house = [holdings.clone(), vec![house]].concat();
    assert_eq!(line_concentration(&with_house).unwrap().lines, 2);

    let short = [holdings, vec![holding("s", Some("S"), -10.0, "security")]].concat();
    assert_eq!(line_concentration(&short), None);
    assert_eq!(line_concentration(&[]), None);
}

#[test]
fn effective_count_ignores_empty_and_negative_values() {
    assert_eq!(effective_count(&[]), 0.0);
    assert_eq!(effective_count(&[0.0, -3.0]), 0.0);
    assert!((effective_count(&[5.0, 5.0, 0.0]) - 2.0).abs() < 1e-9);
}

fn sources(holdings: Option<HoldingsScope>) -> ProfileSources {
    let mut allocations = PortfolioAllocations::default();
    allocations.asset_classes.categories = vec![category("EQUITY", 9_000), category("CASH", 1_000)];
    ProfileSources {
        base_currency: "EUR".to_string(),
        as_of: "2026-12-19".to_string(),
        allocations: Some(allocations),
        holdings,
        performance: None,
        treasury: Some(crate::treasury::TreasuryIncome {
            base_currency: "EUR".to_string(),
            calculation_quality: Default::default(),
            accounts: vec![crate::treasury::TreasuryIncomeAccount {
                id: "current".to_string(),
                name: "Current account".to_string(),
            }],
            months: vec![],
            reserve: TreasuryReserve {
                months_covered: Some(4.0),
                cash: 8_000.0,
                average_monthly_spending: 2_000.0,
                ..TreasuryReserve::default()
            },
            excluded_income: vec![],
        }),
        debt: Some(DebtRatio {
            base_currency: "EUR".to_string(),
            ratio: Some(0.0),
            monthly_payments: 0.0,
            income: None,
            reference: 0.35,
            remaining_capital: 0.0,
            loans: vec![],
            calculation_quality: Default::default(),
        }),
    }
}

fn scope(incomplete: &[&'static str]) -> HoldingsScope {
    HoldingsScope {
        holdings: vec![
            holding("a", Some("A"), 6_000.0, "security"),
            holding("b", Some("B"), 3_000.0, "security"),
        ],
        incomplete_accounts: incomplete
            .iter()
            .map(
                |id| wealthfolio_core::portfolio::holdings::IncompleteHoldingsAccount {
                    account_id: id.to_string(),
                    status: "unavailable",
                    reason_code: "missing_inputs",
                },
            )
            .collect(),
    }
}

#[test]
fn a_failed_source_leaves_only_its_own_line_empty() {
    // The performance source failed: no risk line, every other line stays.
    let profile = assemble_profile(sources(Some(scope(&[]))));
    assert_eq!(profile.risk, None);
    assert!(profile.allocation.is_some());
    assert!(profile.concentration.is_some());
    assert_eq!(profile.reserve.unwrap().months_covered, Some(4.0));
    assert!(profile.debt.is_some());
    // The liabilities failed too: no debt line, the reserve still there.
    let mut failed = sources(Some(scope(&[])));
    failed.debt = None;
    let profile = assemble_profile(failed);
    assert_eq!(profile.debt, None);
    assert!(profile.reserve.is_some());
}

#[test]
fn holdings_read_in_part_leave_the_classes_and_concentration_out() {
    // One account's holdings cannot be read: its share is unknown, so neither the asset
    // classes nor the concentration describe the portfolio.
    let profile = assemble_profile(sources(Some(scope(&["broker"]))));
    assert_eq!(profile.allocation, None);
    assert_eq!(profile.concentration, None);
    assert!(profile.reserve.is_some());
    // Without the holdings at all, completeness is unknown: the same.
    let profile = assemble_profile(sources(None));
    assert_eq!(profile.allocation, None);
}
