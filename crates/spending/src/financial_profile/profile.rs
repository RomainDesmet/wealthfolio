//! The profile's lines, each read from the figure its own screen shows.
use std::collections::{BTreeMap, HashMap};

use rust_decimal::prelude::ToPrimitive;
use wealthfolio_core::portfolio::allocation::{PortfolioAllocations, TaxonomyAllocation};
use wealthfolio_core::portfolio::holdings::{Holding, HoldingType, HoldingsScope};
use wealthfolio_core::portfolio::performance::PerformanceResult;

use super::model::{
    AllocationGroup, AllocationShare, AllocationSummary, ConcentrationSummary, DebtRatio,
    FinancialProfile, ReserveSummary, RiskSummary,
};
use crate::treasury::{TreasuryIncome, TreasuryReserve};

/// What each source gave; `None` where it failed (logged) or had nothing to read.
pub(crate) struct ProfileSources {
    pub base_currency: String,
    pub as_of: String,
    pub allocations: Option<PortfolioAllocations>,
    pub holdings: Option<HoldingsScope>,
    pub performance: Option<PerformanceResult>,
    pub treasury: Option<TreasuryIncome>,
    pub debt: Option<DebtRatio>,
}

/// One line per source: a source that failed leaves its own line empty, never the others.
/// The asset classes and the concentration need every account's holdings: with one read in
/// part, both lines would describe a portfolio that is not the user's, so they stay empty.
pub(crate) fn assemble_profile(sources: ProfileSources) -> FinancialProfile {
    let holdings_complete = sources
        .holdings
        .as_ref()
        .is_some_and(|scope| scope.incomplete_accounts.is_empty());
    FinancialProfile {
        base_currency: sources.base_currency,
        as_of: sources.as_of,
        allocation: sources
            .allocations
            .as_ref()
            .filter(|_| holdings_complete)
            .and_then(|a| allocation_summary(&a.asset_classes)),
        risk: sources.performance.as_ref().and_then(risk_summary),
        reserve: sources
            .treasury
            .as_ref()
            .filter(|treasury| !treasury.accounts.is_empty())
            .map(|treasury| reserve_summary(&treasury.reserve)),
        debt: sources.debt,
        concentration: sources
            .holdings
            .as_ref()
            .filter(|_| holdings_complete)
            .and_then(|scope| line_concentration(&scope.holdings)),
    }
}

/// The profile's family of a top-level asset class of the `asset_classes` taxonomy. Crypto has
/// its own class there (`DIGITAL_ASSETS`, where coins are classified automatically).
pub(crate) fn allocation_group(category_id: &str) -> AllocationGroup {
    match category_id {
        "EQUITY" => AllocationGroup::Equity,
        "FIXED_INCOME" => AllocationGroup::Bonds,
        "CASH" => AllocationGroup::Cash,
        "DIGITAL_ASSETS" => AllocationGroup::Crypto,
        "REAL_ESTATE" => AllocationGroup::RealEstate,
        _ => AllocationGroup::Other,
    }
}

/// The Overview's asset class chart, grouped into the profile's families.
pub(crate) fn allocation_summary(asset_classes: &TaxonomyAllocation) -> Option<AllocationSummary> {
    let mut groups: BTreeMap<AllocationGroup, f64> = BTreeMap::new();
    for category in &asset_classes.categories {
        let value = category.value.to_f64().unwrap_or_default();
        if value.is_finite() && value > 0.0 {
            *groups
                .entry(allocation_group(&category.category_id))
                .or_default() += value;
        }
    }
    let total: f64 = groups.values().sum();
    if total <= 0.0 {
        return None;
    }
    let mut shares: Vec<AllocationShare> = groups
        .into_iter()
        .map(|(group, value)| AllocationShare {
            group,
            value,
            share: value / total,
        })
        .collect();
    shares.sort_by(|a, b| {
        b.value
            .partial_cmp(&a.value)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.group.cmp(&b.group))
    });
    Some(AllocationSummary {
        total_value: total,
        shares,
    })
}

/// The Performance tab's risk figures for the period measured.
pub(crate) fn risk_summary(result: &PerformanceResult) -> Option<RiskSummary> {
    let volatility = result.risk.volatility.and_then(|v| v.to_f64());
    let max_drawdown = result.risk.max_drawdown.and_then(|v| v.to_f64());
    if volatility.is_none() && max_drawdown.is_none() {
        return None;
    }
    Some(RiskSummary {
        volatility,
        max_drawdown,
        from: result.period.start_date.map(|d| d.to_string()),
        to: result.period.end_date.map(|d| d.to_string()),
    })
}

/// The Treasury tab's reserve, as it stands today.
pub(crate) fn reserve_summary(reserve: &TreasuryReserve) -> ReserveSummary {
    ReserveSummary {
        months_covered: reserve.months_covered,
        cash: reserve.cash,
        average_monthly_spending: reserve.average_monthly_spending,
        average_from: reserve.average_from.clone(),
        average_to: reserve.average_to.clone(),
    }
}

/// Effective number of equal parts (inverse Herfindahl index): 1 / Σ wᵢ² over the shares of
/// the positive values. The frontend's `effectiveCount` (lib/exposure.ts) computes the
/// Overview's score the same way.
pub(crate) fn effective_count(values: &[f64]) -> f64 {
    let positive: Vec<f64> = values
        .iter()
        .copied()
        .filter(|v| v.is_finite() && *v > 0.0)
        .collect();
    let total: f64 = positive.iter().sum();
    if total <= 0.0 {
        return 0.0;
    }
    let herfindahl: f64 = positive.iter().map(|v| (v / total).powi(2)).sum();
    if herfindahl > 0.0 {
        1.0 / herfindahl
    } else {
        0.0
    }
}

/// The Overview's concentration score (`lineConcentration` in lib/exposure.ts): one line per
/// asset, cash and alternative assets left out; none with a short line.
pub(crate) fn line_concentration(holdings: &[Holding]) -> Option<ConcentrationSummary> {
    let mut by_asset: HashMap<&str, f64> = HashMap::new();
    for holding in holdings {
        if holding.holding_type == HoldingType::Cash {
            continue;
        }
        if holding
            .asset_kind
            .as_ref()
            .is_some_and(|kind| kind.is_alternative())
        {
            continue;
        }
        let Some(value) = holding.market_value.base.and_then(|v| v.to_f64()) else {
            continue;
        };
        if !value.is_finite() {
            continue;
        }
        if value < 0.0 {
            return None;
        }
        let key = holding
            .instrument
            .as_ref()
            .map(|instrument| instrument.id.as_str())
            .unwrap_or(holding.id.as_str());
        *by_asset.entry(key).or_default() += value;
    }
    let mut values: Vec<f64> = by_asset.into_values().filter(|v| *v > 0.0).collect();
    if values.is_empty() {
        return None;
    }
    values.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    let total: f64 = values.iter().sum();
    let top_ten: f64 = values.iter().take(10).sum();
    Some(ConcentrationSummary {
        lines: values.len(),
        effective_lines: effective_count(&values),
        top_ten_share: top_ten / total,
    })
}

#[cfg(test)]
#[path = "profile_tests.rs"]
mod tests;
