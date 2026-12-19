//! Allocation models for portfolio breakdown by taxonomy.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

/// Allocation breakdown for a single category within a taxonomy.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryAllocation {
    /// Category ID (from taxonomy_categories table)
    pub category_id: String,
    /// Display name of the category
    pub category_name: String,
    /// Color for visualization (hex code)
    pub color: String,
    /// Total value in base currency
    pub value: Decimal,
    /// Percentage of total portfolio (0-100)
    pub percentage: Decimal,
    /// Child category allocations (for drill-down). Only populated for rolled-up categories.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub children: Vec<CategoryAllocation>,
    /// True for the synthetic child holding the part of a parent that carries no sub-category
    /// assignment. Consumers should label it after its parent rather than trusting
    /// `category_name`, which is an English fallback.
    #[serde(default)]
    pub is_residual: bool,
}

/// Allocation breakdown for a single taxonomy.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaxonomyAllocation {
    /// Taxonomy ID
    pub taxonomy_id: String,
    /// Display name of the taxonomy
    pub taxonomy_name: String,
    /// Taxonomy color for UI
    pub color: String,
    /// Allocations per category, sorted by value descending
    pub categories: Vec<CategoryAllocation>,
}

impl TaxonomyAllocation {
    /// Creates an empty allocation for a taxonomy.
    pub fn empty(taxonomy_id: &str, taxonomy_name: &str, color: &str) -> Self {
        Self {
            taxonomy_id: taxonomy_id.to_string(),
            taxonomy_name: taxonomy_name.to_string(),
            color: color.to_string(),
            categories: Vec::new(),
        }
    }
}

/// Complete portfolio allocation breakdown across all taxonomies.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortfolioAllocations {
    /// Asset class allocation (Equity, Debt, Cash, Real Estate, Commodity)
    pub asset_classes: TaxonomyAllocation,
    /// GICS sector allocation (rolled up to top 11 sectors)
    pub sectors: TaxonomyAllocation,
    /// Regional allocation (rolled up to top-level regions)
    pub regions: TaxonomyAllocation,
    /// Risk category allocation (Low, Medium, High, Unknown)
    pub risk_category: TaxonomyAllocation,
    /// Security type allocation (Stock, ETF, Fund, Bond, etc.)
    pub security_types: TaxonomyAllocation,
    /// Custom user-defined taxonomy allocations
    pub custom_groups: Vec<TaxonomyAllocation>,
    /// Total portfolio value in base currency
    pub total_value: Decimal,
}

impl Default for PortfolioAllocations {
    fn default() -> Self {
        Self {
            asset_classes: TaxonomyAllocation::empty("asset_classes", "Asset Classes", "#879a39"),
            sectors: TaxonomyAllocation::empty("industries_gics", "Sectors", "#da702c"),
            regions: TaxonomyAllocation::empty("regions", "Regions", "#8b7ec8"),
            risk_category: TaxonomyAllocation::empty("risk_category", "Risk Category", "#d14d41"),
            security_types: TaxonomyAllocation::empty(
                "instrument_type",
                "Instrument Type",
                "#4385be",
            ),
            custom_groups: Vec::new(),
            total_value: Decimal::ZERO,
        }
    }
}

/// Holdings within an allocation category.
/// Returned by get_holdings_by_allocation for drill-down views.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AllocationHoldings {
    /// Taxonomy ID (e.g., "industries_gics", "asset_classes")
    pub taxonomy_id: String,
    /// Display name of the taxonomy (e.g., "Sectors", "Asset Classes")
    pub taxonomy_name: String,
    /// Category ID within the taxonomy (e.g., "45", "EQUITY")
    pub category_id: String,
    /// Display name of the category (e.g., "Information Technology", "Equity")
    pub category_name: String,
    /// Category color for UI
    pub color: String,
    /// Holdings in this category
    pub holdings: Vec<crate::portfolio::holdings::HoldingSummary>,
    /// Total value of holdings in this category
    pub total_value: Decimal,
    /// Base currency
    pub currency: String,
}

/// A single holding's weighted contribution to one taxonomy category.
/// Split funds can produce multiple rows for the same holding.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HoldingAllocationContribution {
    /// Unique row ID for this holding/category contribution.
    pub id: String,
    /// Original holding ID.
    pub holding_id: String,
    /// Asset ID used for navigation. Cash falls back to the holding ID.
    pub asset_id: String,
    pub account_id: String,
    /// Source account IDs for aggregated holdings.
    #[serde(default)]
    pub source_account_ids: Vec<String>,
    pub symbol: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exchange_mic: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instrument_type: Option<crate::assets::InstrumentType>,
    pub holding_type: crate::portfolio::holdings::HoldingType,
    pub quantity: Decimal,
    pub category_id: String,
    pub category_name: String,
    pub category_color: String,
    /// Weighted market value in base currency.
    pub value: Decimal,
}

/// Holding-level category contributions for one taxonomy.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaxonomyHoldingContributions {
    pub taxonomy_id: String,
    pub taxonomy_name: String,
    pub total_value: Decimal,
    pub currency: String,
    pub contributions: Vec<HoldingAllocationContribution>,
}

/// What kind of line a holding is, for the look-through views: a fund is seen through its
/// composition, a single stock is its own company, a crypto-asset is its own bucket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExposureAssetKind {
    Fund,
    Stock,
    Crypto,
    Other,
}

/// How much of one asset a taxonomy describes, and from where.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExposureCoverage {
    /// Share of the asset the classification describes, 0–1 (weights summed, capped at 1).
    pub covered: Decimal,
    /// Number of categories the asset is split over.
    pub categories: usize,
    /// Distinct assignment sources (`import`, `manual`, `AUTO`…), sorted.
    pub sources: Vec<String>,
    /// Oldest composition date among the assignments that carry one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_of: Option<chrono::NaiveDate>,
    /// The asset had only automatic countries, set aside because for a fund they name a single
    /// country (often its domicile), not its holdings.
    #[serde(default)]
    pub auto_ignored: bool,
}

/// One held asset and how well its country and sector exposure is known.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetExposure {
    pub asset_id: String,
    pub symbol: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exchange_mic: Option<String>,
    pub kind: ExposureAssetKind,
    /// Market value in base currency, all in-scope accounts together.
    pub value: Decimal,
    pub countries: ExposureCoverage,
    pub sectors: ExposureCoverage,
}

/// One asset's part of an exposure category.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExposureContributor {
    pub asset_id: String,
    pub symbol: String,
    pub name: String,
    /// Value this asset brings to the category, in base currency.
    pub value: Decimal,
}

/// One country (or sector) of the look-through portfolio.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExposureCategory {
    pub category_id: String,
    pub category_name: String,
    pub color: String,
    /// Top-level group (the continent of a country); `None` for top-level categories and for
    /// the synthetic "not covered" and crypto rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_name: Option<String>,
    pub value: Decimal,
    /// Share of the invested (non-cash) total, 0–100.
    pub percentage: Decimal,
    /// Assets behind this category, largest first.
    pub contributors: Vec<ExposureContributor>,
}

/// Look-through breakdown of the invested portfolio over one taxonomy.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExposureBreakdown {
    pub taxonomy_id: String,
    /// Real categories, then the "not covered" (`__UNKNOWN__`) and crypto (`__CRYPTO__`) rows,
    /// each sorted by value.
    pub categories: Vec<ExposureCategory>,
    /// Value whose category is known.
    pub covered_value: Decimal,
    /// Value of funds (or parts of funds) whose composition is not known.
    pub uncovered_value: Decimal,
    /// Value of crypto-assets, which have no country nor sector.
    pub crypto_value: Decimal,
}

/// Country and sector exposure of the invested portfolio, looking inside funds through their
/// weighted classifications (`regions` at country level, `industries_gics` at sector level).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LookThroughExposure {
    pub currency: String,
    /// Invested (non-cash) value the percentages refer to.
    pub total_value: Decimal,
    pub countries: ExposureBreakdown,
    pub sectors: ExposureBreakdown,
    /// Every invested asset with its coverage, largest first.
    pub assets: Vec<AssetExposure>,
}
