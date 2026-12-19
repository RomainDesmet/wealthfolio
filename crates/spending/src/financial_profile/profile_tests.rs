use rust_decimal::Decimal;
use serde_json::json;
use wealthfolio_core::portfolio::allocation::{CategoryAllocation, TaxonomyAllocation};
use wealthfolio_core::portfolio::holdings::Holding;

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
