//! Look-through exposure: the invested portfolio seen by country and by sector, looking inside
//! funds through their weighted classifications.
//!
//! A fund split 70 % United States / 5 % Japan in the `regions` taxonomy brings 70 % of its value
//! to the United States, the way the allocation views already weigh split assets. This read
//! model adds what those views do not carry: country-level rows (the allocation rolls countries up
//! to continents), the assets behind each row, and how well each asset is described (share
//! covered, source, composition date) so missing or stale compositions can be shown.

use std::collections::{BTreeSet, HashMap};

use rust_decimal::Decimal;
use rust_decimal_macros::dec;

use crate::errors::Result;
use crate::portfolio::holdings::{Holding, HoldingType};
use crate::taxonomies::{AssetTaxonomyAssignment, Category, TaxonomyWithCategories};

use super::allocation_service::{AllocationService, CRYPTO_CATEGORY_ID, UNKNOWN_CATEGORY_ID};
use super::{
    AssetExposure, ExposureAssetKind, ExposureBreakdown, ExposureCategory, ExposureContributor,
    ExposureCoverage, LookThroughExposure,
};

const REGIONS: &str = "regions";
const SECTORS: &str = "industries_gics";
const INSTRUMENT_TYPE: &str = "instrument_type";
const AUTO_SOURCE: &str = "AUTO";

/// Value of one category while it is being summed, with its contributors by asset.
#[derive(Default)]
struct CategoryTotal {
    value: Decimal,
    by_asset: HashMap<String, Decimal>,
}

/// Display data of one asset, merged over the accounts that hold it.
struct AssetLine {
    symbol: String,
    name: String,
    exchange_mic: Option<String>,
    kind: ExposureAssetKind,
    value: Decimal,
}

impl AllocationService {
    /// Builds the look-through exposure of `holdings`. Only securities count: cash has no country
    /// nor sector, and alternative assets (property, vehicles, liabilities…) are no investment
    /// the percentages could refer to.
    pub(super) fn compute_look_through_exposure(
        &self,
        holdings: &[Holding],
        base_currency: &str,
    ) -> Result<LookThroughExposure> {
        let invested: Vec<&Holding> = holdings
            .iter()
            .filter(|holding| holding.holding_type == HoldingType::Security)
            .collect();
        let total_value: Decimal = invested
            .iter()
            .map(|holding| holding.market_value.base)
            .sum::<Option<Decimal>>()
            .ok_or_else(|| {
                crate::Error::HoldingsUnavailable("exposure valuation is incomplete".into())
            })?;

        let invested_owned: Vec<Holding> = invested.iter().map(|h| (*h).clone()).collect();
        let mut assignments_by_asset = self.collect_assignments_by_asset(&invested_owned)?;
        let taxonomies = self.taxonomy_service.get_taxonomies_with_categories()?;
        let categories_of = |id: &str| -> &[Category] {
            taxonomies
                .iter()
                .find(|twc: &&TaxonomyWithCategories| twc.taxonomy.id == id)
                .map(|twc| twc.categories.as_slice())
                .unwrap_or(&[])
        };
        let region_categories = categories_of(REGIONS);
        let sector_categories = categories_of(SECTORS);
        let instrument_categories = categories_of(INSTRUMENT_TYPE);
        let instrument_top = Self::build_top_level_map(instrument_categories);

        let mut assets: HashMap<String, AssetLine> = HashMap::new();
        for holding in &invested_owned {
            let (asset_id, symbol, name) = Self::holding_display(holding);
            let value = holding.market_value.base.unwrap_or_default();
            let kind = asset_kind(holding, &asset_id, &assignments_by_asset, &instrument_top);
            assets
                .entry(asset_id)
                .and_modify(|line| line.value += value)
                .or_insert(AssetLine {
                    symbol,
                    name,
                    exchange_mic: holding
                        .instrument
                        .as_ref()
                        .and_then(|instrument| instrument.exchange_mic.clone()),
                    kind,
                    value,
                });
        }

        // The provider gives a fund one country, its own (often its domicile): that is not what
        // the fund holds. A fund whose countries are all automatic is not covered until its
        // composition is imported.
        let mut auto_country_ignored: BTreeSet<String> = BTreeSet::new();
        for (asset_id, line) in &assets {
            if line.kind != ExposureAssetKind::Fund {
                continue;
            }
            let Some(assignments) = assignments_by_asset.get_mut(asset_id) else {
                continue;
            };
            let mut regions = assignments
                .iter()
                .filter(|assignment| assignment.taxonomy_id == REGIONS)
                .peekable();
            if regions.peek().is_some()
                && regions.all(|assignment| assignment.source == AUTO_SOURCE)
            {
                assignments.retain(|assignment| assignment.taxonomy_id != REGIONS);
                auto_country_ignored.insert(asset_id.clone());
            }
        }

        let countries = self.breakdown(
            &invested_owned,
            REGIONS,
            region_categories,
            false,
            &assignments_by_asset,
            &assets,
            total_value,
        );
        let sectors = self.breakdown(
            &invested_owned,
            SECTORS,
            sector_categories,
            true,
            &assignments_by_asset,
            &assets,
            total_value,
        );

        let mut asset_rows: Vec<AssetExposure> = assets
            .into_iter()
            .map(|(asset_id, line)| {
                let assignments = assignments_by_asset.get(&asset_id);
                AssetExposure {
                    countries: ExposureCoverage {
                        auto_ignored: auto_country_ignored.contains(&asset_id),
                        ..coverage(assignments, REGIONS)
                    },
                    sectors: coverage(assignments, SECTORS),
                    asset_id,
                    symbol: line.symbol,
                    name: line.name,
                    exchange_mic: line.exchange_mic,
                    kind: line.kind,
                    value: line.value,
                }
            })
            .collect();
        asset_rows.sort_by(|a, b| {
            b.value
                .cmp(&a.value)
                .then_with(|| a.symbol.cmp(&b.symbol))
                .then_with(|| a.asset_id.cmp(&b.asset_id))
        });

        Ok(LookThroughExposure {
            currency: base_currency.to_string(),
            total_value,
            countries,
            sectors,
            assets: asset_rows,
        })
    }

    /// One taxonomy's look-through rows. Countries stay at the level they were assigned (no
    /// roll-up to continents, which the regions allocation already shows); sectors roll up to
    /// the eleven GICS sectors.
    #[allow(clippy::too_many_arguments)]
    fn breakdown(
        &self,
        holdings: &[Holding],
        taxonomy_id: &str,
        categories: &[Category],
        rollup_to_top_level: bool,
        assignments_by_asset: &HashMap<String, Vec<AssetTaxonomyAssignment>>,
        assets: &HashMap<String, AssetLine>,
        total_value: Decimal,
    ) -> ExposureBreakdown {
        let top_level_map = Self::build_top_level_map(categories);
        let identity_map: HashMap<&str, &str> = categories
            .iter()
            .map(|category| (category.id.as_str(), category.id.as_str()))
            .collect();
        let share_map = if rollup_to_top_level {
            &top_level_map
        } else {
            &identity_map
        };
        let category_by_id: HashMap<&str, &Category> = categories
            .iter()
            .map(|category| (category.id.as_str(), category))
            .collect();

        let mut totals: HashMap<String, CategoryTotal> = HashMap::new();
        for holding in holdings {
            let Some(market_value) = holding.market_value.base else {
                continue;
            };
            let (asset_id, _, _) = Self::holding_display(holding);
            let shares = self.contribution_shares_for_holding(
                holding,
                taxonomy_id,
                rollup_to_top_level,
                share_map,
                assignments_by_asset,
                &HashMap::new(),
                true,
            );
            for share in shares {
                let value = market_value * share.share;
                let total = totals.entry(share.category_id).or_default();
                total.value += value;
                *total.by_asset.entry(asset_id.clone()).or_default() += value;
            }
        }

        let mut covered_value = Decimal::ZERO;
        let mut uncovered_value = Decimal::ZERO;
        let mut crypto_value = Decimal::ZERO;
        let mut real: Vec<ExposureCategory> = Vec::new();
        let mut synthetic: Vec<ExposureCategory> = Vec::new();
        for (category_id, total) in totals {
            if total.value <= Decimal::ZERO {
                continue;
            }
            let (category_name, color) =
                Self::category_display(&category_by_id, &category_id, "#808080");
            let is_synthetic =
                category_id == UNKNOWN_CATEGORY_ID || category_id == CRYPTO_CATEGORY_ID;
            match category_id.as_str() {
                UNKNOWN_CATEGORY_ID => uncovered_value += total.value,
                CRYPTO_CATEGORY_ID => crypto_value += total.value,
                _ => covered_value += total.value,
            }
            let group_id = if is_synthetic {
                None
            } else {
                top_level_map
                    .get(category_id.as_str())
                    .filter(|top| **top != category_id.as_str())
                    .map(|top| (*top).to_string())
            };
            let group_name = group_id
                .as_deref()
                .and_then(|id| category_by_id.get(id).map(|category| category.name.clone()));
            let mut contributors: Vec<ExposureContributor> = total
                .by_asset
                .into_iter()
                .filter(|(_, value)| *value > Decimal::ZERO)
                .map(|(asset_id, value)| {
                    let (symbol, name) = assets
                        .get(&asset_id)
                        .map(|line| (line.symbol.clone(), line.name.clone()))
                        .unwrap_or_else(|| (asset_id.clone(), asset_id.clone()));
                    ExposureContributor {
                        asset_id,
                        symbol,
                        name,
                        value,
                    }
                })
                .collect();
            contributors.sort_by(|a, b| {
                b.value
                    .cmp(&a.value)
                    .then_with(|| a.asset_id.cmp(&b.asset_id))
            });
            let row = ExposureCategory {
                category_id,
                category_name,
                color,
                group_id,
                group_name,
                value: total.value,
                percentage: percentage(total.value, total_value),
                contributors,
            };
            if is_synthetic {
                synthetic.push(row);
            } else {
                real.push(row);
            }
        }
        let by_value = |a: &ExposureCategory, b: &ExposureCategory| {
            b.value
                .cmp(&a.value)
                .then_with(|| a.category_id.cmp(&b.category_id))
        };
        real.sort_by(by_value);
        synthetic.sort_by(by_value);
        real.extend(synthetic);

        ExposureBreakdown {
            taxonomy_id: taxonomy_id.to_string(),
            categories: real,
            covered_value,
            uncovered_value,
            crypto_value,
        }
    }
}

fn percentage(value: Decimal, total: Decimal) -> Decimal {
    if total > Decimal::ZERO {
        (value / total * dec!(100)).round_dp(2)
    } else {
        Decimal::ZERO
    }
}

/// Fund (ETF, mutual fund…), single stock, crypto-asset or anything else, from the instrument
/// type classification and, failing it, the instrument type of the asset.
fn asset_kind(
    holding: &Holding,
    asset_id: &str,
    assignments_by_asset: &HashMap<String, Vec<AssetTaxonomyAssignment>>,
    instrument_top: &HashMap<&str, &str>,
) -> ExposureAssetKind {
    if AllocationService::is_crypto_holding(holding, assignments_by_asset) {
        return ExposureAssetKind::Crypto;
    }
    let instrument_type = assignments_by_asset.get(asset_id).and_then(|assignments| {
        assignments
            .iter()
            .filter(|assignment| assignment.taxonomy_id == INSTRUMENT_TYPE)
            .max_by_key(|assignment| assignment.weight)
    });
    if let Some(assignment) = instrument_type {
        let top = instrument_top
            .get(assignment.category_id.as_str())
            .copied()
            .unwrap_or(assignment.category_id.as_str());
        return match top {
            "FUND" | "ETP" => ExposureAssetKind::Fund,
            "EQUITY_SECURITY" => ExposureAssetKind::Stock,
            "DIGITAL_ASSET" => ExposureAssetKind::Crypto,
            _ => ExposureAssetKind::Other,
        };
    }
    match holding
        .instrument
        .as_ref()
        .and_then(|instrument| instrument.instrument_type.as_ref())
    {
        Some(crate::assets::InstrumentType::Equity) => ExposureAssetKind::Stock,
        _ => ExposureAssetKind::Other,
    }
}

/// How much of an asset one taxonomy describes.
fn coverage(
    assignments: Option<&Vec<AssetTaxonomyAssignment>>,
    taxonomy_id: &str,
) -> ExposureCoverage {
    let rows: Vec<&AssetTaxonomyAssignment> = assignments
        .map(|assignments| {
            assignments
                .iter()
                .filter(|assignment| assignment.taxonomy_id == taxonomy_id && assignment.weight > 0)
                .collect()
        })
        .unwrap_or_default();
    let weight: i32 = rows.iter().map(|assignment| assignment.weight).sum();
    let sources: BTreeSet<String> = rows
        .iter()
        .map(|assignment| assignment.source.clone())
        .collect();
    ExposureCoverage {
        covered: (Decimal::from(weight.min(10_000)) / dec!(10000)).round_dp(4),
        categories: rows.len(),
        sources: sources.into_iter().collect(),
        as_of: rows.iter().filter_map(|assignment| assignment.as_of).min(),
        auto_ignored: false,
    }
}
