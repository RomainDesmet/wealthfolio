//! Asset allocation tool - get portfolio allocation using AllocationService.

use rust_decimal::prelude::ToPrimitive;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use wealthfolio_core::accounts::{account_supports_purpose, AccountPurpose};

use super::account_scope::portfolio_account_ids;
use crate::env::AgentEnvironment;
use crate::scope::AgentScope;
use crate::tool::{AgentTool, AgentToolAccess, AgentToolError, AgentToolResult};

/// Arguments for the get_asset_allocation tool.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GetAssetAllocationArgs {
    /// Account ID. Omit for all accounts.
    #[serde(default)]
    pub account_id: Option<String>,

    /// Grouping method: "class", "sector", "region", "country", "risk", or "security_type".
    #[serde(default = "default_group_by")]
    pub group_by: String,

    /// Optional: taxonomy ID for drill-down (e.g., "industries_gics").
    pub taxonomy_id: Option<String>,

    /// Optional: category ID for drill-down (e.g., "TECHNOLOGY").
    pub category_id: Option<String>,
}

fn default_group_by() -> String {
    "class".to_string()
}

/// DTO for allocation category in tool output.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AllocationDto {
    pub category_id: String,
    pub category_name: String,
    pub value: f64,
    pub percentage: f64,
    pub color: String,
}

/// DTO for holding in drill-down output.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HoldingDto {
    pub symbol: String,
    pub name: Option<String>,
    pub value: f64,
    pub weight: f64,
}

/// Output envelope for asset allocation tool.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GetAssetAllocationOutput {
    /// Allocation categories (for allocation mode).
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub allocations: Vec<AllocationDto>,

    /// Total portfolio value.
    pub total_value: f64,

    /// Base currency.
    pub currency: String,

    /// Grouping method used.
    pub group_by: String,

    /// Taxonomy ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub taxonomy_id: Option<String>,

    /// Taxonomy name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub taxonomy_name: Option<String>,

    /// Holdings in category (for drill-down mode).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub holdings: Option<Vec<HoldingDto>>,

    /// Category name when in drill-down mode.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_name: Option<String>,

    /// For sector, region and country groupings: how much of the invested value the
    /// look-through describes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look_through: Option<LookThroughDto>,
}

/// Coverage of a look-through grouping (sector, region, country).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LookThroughDto {
    /// Invested (non-cash) value the percentages refer to.
    pub invested_value: f64,
    /// Share of the invested value whose country or sector is known, 0–100.
    pub covered_percent: f64,
    /// Share held in funds whose composition is not known ("__UNKNOWN__" row), 0–100.
    pub uncovered_percent: f64,
    /// Share held in crypto-assets ("__CRYPTO__" row), 0–100.
    pub crypto_percent: f64,
    /// Oldest composition date (ISO) among the weights used, to judge their freshness.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oldest_composition_date: Option<String>,
    pub note: String,
}

const LOOK_THROUGH_NOTE: &str = "Funds and ETFs are seen through their composition: each fund \
     brings its value to the countries and sectors it holds, weighted by the classification \
     weights (for synthetic/swap ETFs, the replicated index). Single stocks count as their own \
     company. \"__UNKNOWN__\" is the part of funds whose composition is not known; crypto-assets \
     are their own \"__CRYPTO__\" row.";

fn look_through_dto(
    breakdown: &wealthfolio_core::portfolio::allocation::ExposureBreakdown,
    exposure: &wealthfolio_core::portfolio::allocation::LookThroughExposure,
    countries: bool,
) -> LookThroughDto {
    let total = exposure.total_value;
    let percent = |value: rust_decimal::Decimal| {
        if total > rust_decimal::Decimal::ZERO {
            (value / total * rust_decimal::Decimal::ONE_HUNDRED)
                .round_dp(2)
                .to_f64()
                .unwrap_or(0.0)
        } else {
            0.0
        }
    };
    let oldest = exposure
        .assets
        .iter()
        .filter_map(|asset| {
            if countries {
                asset.countries.as_of
            } else {
                asset.sectors.as_of
            }
        })
        .min();
    LookThroughDto {
        invested_value: total.to_f64().unwrap_or(0.0),
        covered_percent: percent(breakdown.covered_value),
        uncovered_percent: percent(breakdown.uncovered_value),
        crypto_percent: percent(breakdown.crypto_value),
        oldest_composition_date: oldest.map(|date| date.format("%Y-%m-%d").to_string()),
        note: LOOK_THROUGH_NOTE.to_string(),
    }
}

/// Tool to get portfolio asset allocation.
pub struct GetAssetAllocation;

#[async_trait::async_trait]
impl AgentTool for GetAssetAllocation {
    fn name(&self) -> &'static str {
        "get_asset_allocation"
    }

    fn description(&self) -> &'static str {
        "Get portfolio asset allocation breakdown. Can group by asset class, sector, region, country, risk level, or security type. Sector, region and country look inside funds and ETFs (look-through, weighted by their composition) and report how much of the invested value is covered. Supports drill-down to see holdings within a specific category."
    }

    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "accountId": {
                    "type": ["string", "null"],
                    "description": "Account ID to get allocation for. Omit for all accounts."
                },
                "groupBy": {
                    "type": "string",
                    "enum": ["class", "sector", "region", "country", "risk", "security_type"],
                    "description": "Grouping: 'class' (Equity/Fixed Income/Cash), 'sector' (Technology/Healthcare/etc, look-through), 'region' (Europe/Americas/etc, look-through), 'country' (United States/Japan/etc, look-through of funds), 'risk' (Low/Medium/High), 'security_type' (Stock/ETF/Bond)",
                    "default": "class"
                },
                "taxonomyId": {
                    "type": ["string", "null"],
                    "description": "For drill-down: taxonomy ID (use value from previous allocation response)"
                },
                "categoryId": {
                    "type": ["string", "null"],
                    "description": "For drill-down: category ID to show holdings for (use value from previous allocation response)"
                }
            },
            "required": []
        })
    }

    fn required_scopes(&self) -> &'static [AgentScope] {
        &[AgentScope::HoldingsRead]
    }

    fn access_level(&self) -> AgentToolAccess {
        AgentToolAccess::Read
    }

    async fn call(
        &self,
        env: Arc<dyn AgentEnvironment>,
        args: serde_json::Value,
    ) -> Result<AgentToolResult, AgentToolError> {
        let args: GetAssetAllocationArgs = serde_json::from_value(args)?;
        let base_currency = env.base_currency();
        let account_id = args.account_id.as_deref().filter(|id| !id.is_empty());
        let group_by = args.group_by.to_lowercase();
        let scoped_account_ids = if let Some(account_id) = account_id {
            let account = env
                .account_service()
                .get_account(account_id)
                .map_err(|e| AgentToolError::ExecutionFailed(e.to_string()))?;
            if !account_supports_purpose(&account.account_type, AccountPurpose::Holdings) {
                Some(Vec::new())
            } else {
                None
            }
        } else {
            Some(portfolio_account_ids(
                env.as_ref(),
                AccountPurpose::Holdings,
            )?)
        };

        // Drill-down mode: return holdings for a specific category
        if let (Some(taxonomy_id), Some(category_id)) = (&args.taxonomy_id, &args.category_id) {
            let result = if let Some(account_ids) = &scoped_account_ids {
                env.allocation_service()
                    .get_holdings_by_allocation_for_accounts(
                        account_ids,
                        &base_currency,
                        taxonomy_id,
                        category_id,
                        "all",
                    )
                    .await
                    .map_err(|e| AgentToolError::ExecutionFailed(e.to_string()))?
            } else {
                env.allocation_service()
                    .get_holdings_by_allocation(
                        account_id.expect("single-account branch checked"),
                        &base_currency,
                        taxonomy_id,
                        category_id,
                    )
                    .await
                    .map_err(|e| AgentToolError::ExecutionFailed(e.to_string()))?
            };

            let holding_dtos: Vec<HoldingDto> = result
                .holdings
                .into_iter()
                .map(|h| HoldingDto {
                    symbol: h.symbol,
                    name: h.name,
                    value: h.market_value.to_f64().unwrap_or(0.0),
                    weight: h.weight_in_category.to_f64().unwrap_or(0.0),
                })
                .collect();

            let output = GetAssetAllocationOutput {
                holdings: Some(holding_dtos),
                total_value: result.total_value.to_f64().unwrap_or(0.0),
                currency: result.currency,
                group_by,
                taxonomy_id: Some(result.taxonomy_id),
                taxonomy_name: Some(result.taxonomy_name),
                category_name: Some(result.category_name),
                ..Default::default()
            };
            return Ok(AgentToolResult {
                content: serde_json::to_value(output)?,
            });
        }

        let exposure_account_ids: Vec<String> = match &scoped_account_ids {
            Some(account_ids) => account_ids.clone(),
            None => vec![account_id
                .expect("single-account branch checked")
                .to_string()],
        };
        let look_through_group = matches!(group_by.as_str(), "sector" | "region" | "country");
        let exposure = if look_through_group {
            Some(
                env.allocation_service()
                    .get_look_through_exposure(&exposure_account_ids, &base_currency, "all")
                    .await
                    .map_err(|e| AgentToolError::ExecutionFailed(e.to_string()))?,
            )
        } else {
            None
        };

        if group_by == "country" {
            let exposure = exposure.expect("country grouping loads the exposure");
            let allocation_dtos = exposure
                .countries
                .categories
                .iter()
                .map(|c| AllocationDto {
                    category_id: c.category_id.clone(),
                    category_name: c.category_name.clone(),
                    value: c.value.to_f64().unwrap_or(0.0),
                    percentage: c.percentage.to_f64().unwrap_or(0.0),
                    color: c.color.clone(),
                })
                .collect();
            let output = GetAssetAllocationOutput {
                allocations: allocation_dtos,
                total_value: exposure.total_value.to_f64().unwrap_or(0.0),
                currency: base_currency,
                group_by,
                taxonomy_id: Some(exposure.countries.taxonomy_id.clone()),
                taxonomy_name: Some("Countries".to_string()),
                look_through: Some(look_through_dto(&exposure.countries, &exposure, true)),
                ..Default::default()
            };
            return Ok(AgentToolResult {
                content: serde_json::to_value(output)?,
            });
        }

        // Allocation mode: get allocation breakdown
        let allocations = if let Some(account_ids) = &scoped_account_ids {
            env.allocation_service()
                .get_portfolio_allocations_for_accounts(account_ids, &base_currency, "all")
                .await
                .map_err(|e| AgentToolError::ExecutionFailed(e.to_string()))?
        } else {
            env.allocation_service()
                .get_portfolio_allocations(
                    account_id.expect("single-account branch checked"),
                    &base_currency,
                )
                .await
                .map_err(|e| AgentToolError::ExecutionFailed(e.to_string()))?
        };

        // Select the taxonomy based on group_by
        let taxonomy = match group_by.as_str() {
            "class" => &allocations.asset_classes,
            "sector" => &allocations.sectors,
            "region" => &allocations.regions,
            "risk" => &allocations.risk_category,
            "security_type" => &allocations.security_types,
            _ => {
                return Err(AgentToolError::ExecutionFailed(format!(
                    "Invalid groupBy value '{}'. Must be 'class', 'sector', 'region', 'country', 'risk', or 'security_type'.",
                    group_by
                )));
            }
        };

        let is_sector = group_by == "sector";
        // Convert categories to DTOs
        let allocation_dtos: Vec<AllocationDto> = taxonomy
            .categories
            .iter()
            .map(|c| AllocationDto {
                category_id: c.category_id.clone(),
                category_name: c.category_name.clone(),
                value: c.value.to_f64().unwrap_or(0.0),
                percentage: c.percentage.to_f64().unwrap_or(0.0),
                color: c.color.clone(),
            })
            .collect();

        let output = GetAssetAllocationOutput {
            allocations: allocation_dtos,
            total_value: allocations.total_value.to_f64().unwrap_or(0.0),
            currency: base_currency,
            group_by,
            taxonomy_id: Some(taxonomy.taxonomy_id.clone()),
            taxonomy_name: Some(taxonomy.taxonomy_name.clone()),
            look_through: exposure.as_ref().map(|exposure| {
                if is_sector {
                    look_through_dto(&exposure.sectors, exposure, false)
                } else {
                    look_through_dto(&exposure.countries, exposure, true)
                }
            }),
            ..Default::default()
        };
        Ok(AgentToolResult {
            content: serde_json::to_value(output)?,
        })
    }
}

#[cfg(test)]
mod nullable_schema_tests {
    use super::*;

    #[test]
    fn optional_ids_accept_null_in_schema_and_arguments() {
        let schema = GetAssetAllocation.input_schema();
        for field in ["accountId", "taxonomyId", "categoryId"] {
            assert_eq!(
                schema["properties"][field]["type"],
                serde_json::json!(["string", "null"])
            );
        }
        let args: GetAssetAllocationArgs = serde_json::from_value(
            serde_json::json!({"accountId":null,"taxonomyId":null,"categoryId":null}),
        )
        .unwrap();
        assert!(args.account_id.is_none());
        assert!(args.taxonomy_id.is_none());
        assert!(args.category_id.is_none());
        assert_eq!(args.group_by, "class");
    }
}

#[cfg(test)]
mod look_through_tests {
    use super::*;
    use rust_decimal::Decimal;

    fn dec(value: i64) -> Decimal {
        Decimal::from(value)
    }
    use wealthfolio_core::portfolio::allocation::{
        AssetExposure, ExposureAssetKind, ExposureBreakdown, ExposureCoverage, LookThroughExposure,
    };

    fn coverage(as_of: Option<(i32, u32, u32)>) -> ExposureCoverage {
        ExposureCoverage {
            covered: dec(1),
            categories: 1,
            sources: vec!["import".to_string()],
            as_of: as_of.and_then(|(y, m, d)| chrono::NaiveDate::from_ymd_opt(y, m, d)),
            auto_ignored: false,
        }
    }

    #[test]
    fn reports_coverage_shares_and_the_oldest_composition() {
        let countries = ExposureBreakdown {
            taxonomy_id: "regions".to_string(),
            categories: vec![],
            covered_value: dec(780),
            uncovered_value: dec(120),
            crypto_value: dec(100),
        };
        let asset = |id: &str, as_of| AssetExposure {
            asset_id: id.to_string(),
            symbol: id.to_string(),
            name: id.to_string(),
            exchange_mic: None,
            kind: ExposureAssetKind::Fund,
            value: dec(1),
            countries: coverage(as_of),
            sectors: coverage(None),
        };
        let exposure = LookThroughExposure {
            currency: "EUR".to_string(),
            total_value: dec(1000),
            countries: countries.clone(),
            sectors: ExposureBreakdown {
                taxonomy_id: "industries_gics".to_string(),
                ..countries.clone()
            },
            assets: vec![
                asset("A", Some((2026, 11, 30))),
                asset("B", Some((2026, 6, 30))),
                asset("C", None),
            ],
        };

        let dto = look_through_dto(&exposure.countries, &exposure, true);
        assert_eq!(dto.invested_value, 1000.0);
        assert_eq!(dto.covered_percent, 78.0);
        assert_eq!(dto.uncovered_percent, 12.0);
        assert_eq!(dto.crypto_percent, 10.0);
        assert_eq!(dto.oldest_composition_date.as_deref(), Some("2026-06-30"));
        assert!(dto.note.contains("__UNKNOWN__"));

        let sectors = look_through_dto(&exposure.sectors, &exposure, false);
        assert_eq!(sectors.oldest_composition_date, None);
    }
}
