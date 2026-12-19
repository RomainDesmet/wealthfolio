//! « Fiscalité et frais » for agents: each account's latent tax (what would
//! be due if everything were withdrawn today), its value after that tax, what
//! its next seniority milestone changes, and what its fees cost per year and
//! over 10, 20 and 30 years.
//!
//! Estimates, outside any personal situation; nothing here is advice.

use std::sync::Arc;

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::json;
use wealthfolio_core::envelopes::{
    AccountFiscal, FeeLine, FiscalSettings, FiscalTotals, FEE_LINES,
};

use crate::env::AgentEnvironment;
use crate::scope::AgentScope;
use crate::tool::{AgentTool, AgentToolAccess, AgentToolError, AgentToolResult};

const NOTE: &str = "Informative estimates in euros, out of any personal situation (option for the barème, losses carried forward, other withdrawals this year, versements before 27 September 2017). Latent tax: the tax due if each account were emptied today, from its gain (value minus net versements; for a compte-titres or crypto-actifs, the positions' unrealised gain) and the rules dated in Settings > Envelopes. A PER is explained, not computed. Fee projections assume a gross yearly return (settings.assumedReturnPct): an assumption, not a forecast. Not tax or investment advice.";

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GetEnvelopeTaxAndFeesArgs {
    #[serde(default)]
    pub account_id: Option<String>,
    /// Gross yearly return for the fee projection, percent; the stored
    /// assumption otherwise.
    #[serde(default)]
    pub assumed_return_pct: Option<Decimal>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GetEnvelopeTaxAndFeesOutput {
    pub currency: String,
    pub settings: FiscalSettings,
    pub accounts: Vec<AccountFiscal>,
    /// Totals of every active account (also when one account is asked).
    pub totals: FiscalTotals,
    /// The positions whose ongoing charges cost the most, then those whose
    /// charges are unknown.
    pub fee_lines: Vec<FeeLine>,
    pub note: &'static str,
}

/// A wrong assumed return is the caller's to fix; anything else failed here.
fn tool_error(error: wealthfolio_core::Error) -> AgentToolError {
    match error {
        wealthfolio_core::Error::Validation(_) => AgentToolError::InvalidInput(error.to_string()),
        other => AgentToolError::ExecutionFailed(other.to_string()),
    }
}

/// Reads each account's latent tax and fees.
pub struct GetEnvelopeTaxAndFees;

#[async_trait::async_trait]
impl AgentTool for GetEnvelopeTaxAndFees {
    fn name(&self) -> &'static str {
        "get_envelope_tax_and_fees"
    }

    fn description(&self) -> &'static str {
        "Estimate, for each active account with a valuation, the French tax due if it were emptied today (latent tax) and what its fees cost. Per account: envelope type, value, net versements, taxable gain, income tax and prélèvements sociaux with the rates used (PEA 12.8 % before 5 years then 0 %; assurance-vie 12.8 % before 8 years, then the household's yearly allowance and 7.5 % up to 150 000 EUR of premiums; compte-titres and crypto on unrealised gains; livrets exempt; CEL, PEL and compte à terme taxed every year so nothing on withdrawal; PER explained, not computed), value after tax, the next seniority milestone with the date and how much the household's latent tax would fall then, yearly fees (funds' ongoing charges, management and custody fees, fees on last year's versements) and their cost over 10, 20 and 30 years at an assumed gross return. Also totals and the positions whose ongoing charges cost the most. Amounts in EUR, estimates only (see note)."
    }

    fn input_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "accountId": { "type": "string", "description": "Only this account (id from get_accounts); totals stay the household's." },
                "assumedReturnPct": { "type": "number", "description": "Gross yearly return for the fee projection, in percent (-50 to 50). Default: the user's setting (5 unless changed)." }
            }
        })
    }

    /// Values and gains are holdings data, as for get_net_worth.
    fn required_scopes(&self) -> &'static [AgentScope] {
        &[AgentScope::AccountsRead, AgentScope::HoldingsRead]
    }

    fn access_level(&self) -> AgentToolAccess {
        AgentToolAccess::Read
    }

    async fn call(
        &self,
        env: Arc<dyn AgentEnvironment>,
        args: serde_json::Value,
    ) -> Result<AgentToolResult, AgentToolError> {
        let args: GetEnvelopeTaxAndFeesArgs = serde_json::from_value(args)?;
        let overview = env
            .envelope_service()
            .get_fiscal_overview(args.assumed_return_pct)
            .await
            .map_err(tool_error)?;
        let mut accounts = overview.accounts;
        let mut fee_lines = overview.fee_lines;
        if let Some(id) = args
            .account_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
        {
            accounts.retain(|account| account.account.id == id);
            if accounts.is_empty() {
                return Err(AgentToolError::InvalidInput(format!(
                    "No active account {id} with an envelope view; get_accounts lists the accounts"
                )));
            }
            fee_lines.retain(|line| line.account_id == id);
        }
        fee_lines.truncate(FEE_LINES);
        Ok(AgentToolResult {
            content: serde_json::to_value(GetEnvelopeTaxAndFeesOutput {
                currency: overview.currency,
                settings: overview.settings,
                accounts,
                totals: overview.totals,
                fee_lines,
                note: NOTE,
            })?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    use chrono::NaiveDate;
    use wealthfolio_core::accounts::Account;
    use wealthfolio_core::envelopes::{
        build_fiscal_overview, AccountEnvelope, AccountEnvelopeOverview, AccountFiscalData,
        EnvelopeFacts, EnvelopeRule, EnvelopeRuleKind, EnvelopeRuleSet, EnvelopeServiceTrait,
        EnvelopeType, FiscalInputs, FiscalOverview, FundPosition,
    };

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    struct FakeFiscal;

    fn overview(return_pct: Decimal) -> FiscalOverview {
        let account = |id: &str| Account {
            id: id.into(),
            name: format!("Account {id}"),
            account_type: "SECURITIES".into(),
            currency: "EUR".into(),
            is_active: true,
            ..Default::default()
        };
        let accounts = vec![account("pea"), account("cto")];
        let envelope = |id: &str, envelope_type| {
            let mut facts = EnvelopeFacts::new(envelope_type);
            facts.opening_date = Some(day(2024, 3, 15));
            AccountEnvelope {
                account_id: id.into(),
                facts,
                created_at: chrono::Utc::now().naive_utc(),
                updated_at: chrono::Utc::now().naive_utc(),
            }
        };
        let envelopes = vec![
            envelope("pea", EnvelopeType::Pea),
            envelope("cto", EnvelopeType::Cto),
        ];
        let rule = |envelope_type, kind, value| EnvelopeRule {
            envelope_type,
            kind,
            value,
            effective_from: day(2026, 1, 1),
            source_url: None,
        };
        let rules = vec![
            rule(
                EnvelopeType::Pea,
                EnvelopeRuleKind::MilestoneYears,
                Decimal::from(5),
            ),
            rule(
                EnvelopeType::Pea,
                EnvelopeRuleKind::IncomeTaxPct,
                Decimal::new(128, 1),
            ),
            rule(
                EnvelopeType::Pea,
                EnvelopeRuleKind::SocialChargesPct,
                Decimal::new(186, 1),
            ),
            rule(
                EnvelopeType::Pea,
                EnvelopeRuleKind::IncomeTaxAfterMilestonePct,
                Decimal::ZERO,
            ),
            rule(
                EnvelopeType::Cto,
                EnvelopeRuleKind::IncomeTaxPct,
                Decimal::new(128, 1),
            ),
            rule(
                EnvelopeType::Cto,
                EnvelopeRuleKind::SocialChargesPct,
                Decimal::new(186, 1),
            ),
        ];
        let data = |value, net, positions| AccountFiscalData {
            valued_on: day(2026, 12, 19),
            value,
            positions_value: value,
            net_contribution: net,
            withdrawal_basis: Some(net),
            cost_basis: Some(net),
            positions,
            ..Default::default()
        };
        let fund = |id: String, pct: i64| FundPosition {
            asset_id: id,
            name: None,
            symbol: None,
            value: Decimal::from(1000),
            ongoing_charges_pct: Some(Decimal::new(pct, 2)),
            source: None,
        };
        // The PEA's funds all cost more than the compte-titres' one.
        let pea_funds = (0..15).map(|n| fund(format!("pea-{n}"), 150)).collect();
        let mut by_account = HashMap::new();
        by_account.insert(
            "pea".to_string(),
            data(Decimal::from(30000), Decimal::from(20000), pea_funds),
        );
        by_account.insert(
            "cto".to_string(),
            data(
                Decimal::from(15000),
                Decimal::from(10000),
                vec![fund("cto-fund".to_string(), 20)],
            ),
        );
        let settings = wealthfolio_core::envelopes::FiscalSettings {
            assumed_return_pct: return_pct,
            ..Default::default()
        };
        build_fiscal_overview(
            &FiscalInputs {
                accounts: &accounts,
                envelopes: &envelopes,
                rules: &rules,
                today: day(2026, 12, 19),
                settings,
                data: &by_account,
                unconverted: &[],
                positions_unavailable: &[],
            },
            "EUR",
            &|euros| Some(euros),
        )
    }

    #[async_trait::async_trait]
    impl EnvelopeServiceTrait for FakeFiscal {
        fn get_overviews(&self) -> wealthfolio_core::Result<Vec<AccountEnvelopeOverview>> {
            Ok(vec![])
        }
        fn get_account_overview(
            &self,
            _: &str,
        ) -> wealthfolio_core::Result<AccountEnvelopeOverview> {
            unreachable!()
        }
        async fn save_envelope(
            &self,
            _: &str,
            _: EnvelopeFacts,
        ) -> wealthfolio_core::Result<AccountEnvelopeOverview> {
            unreachable!()
        }
        async fn delete_envelope(&self, _: &str) -> wealthfolio_core::Result<()> {
            unreachable!()
        }
        async fn save_envelope_reviewed(
            &self,
            _: &str,
            _: Option<EnvelopeFacts>,
            _: Option<EnvelopeFacts>,
        ) -> wealthfolio_core::Result<AccountEnvelopeOverview> {
            unreachable!()
        }
        fn get_rules(&self) -> wealthfolio_core::Result<Vec<EnvelopeRule>> {
            Ok(vec![])
        }
        async fn save_rule_set(
            &self,
            _: EnvelopeRuleSet,
        ) -> wealthfolio_core::Result<Vec<EnvelopeRule>> {
            unreachable!()
        }
        async fn delete_rule_set(
            &self,
            _: NaiveDate,
        ) -> wealthfolio_core::Result<Vec<EnvelopeRule>> {
            unreachable!()
        }
        fn today(&self) -> NaiveDate {
            day(2026, 12, 19)
        }
        async fn get_fiscal_overview(
            &self,
            assumed_return_pct: Option<Decimal>,
        ) -> wealthfolio_core::Result<FiscalOverview> {
            Ok(overview(assumed_return_pct.unwrap_or(Decimal::from(5))))
        }
    }

    struct Env;

    #[async_trait::async_trait]
    impl AgentEnvironment for Env {
        fn base_currency(&self) -> String {
            "EUR".to_string()
        }
        fn envelope_service(&self) -> Arc<dyn EnvelopeServiceTrait> {
            Arc::new(FakeFiscal)
        }
        crate::tools::test_support::unreachable_services!(@each
            account_service: dyn wealthfolio_core::accounts::AccountServiceTrait,
            activity_service: dyn wealthfolio_core::activities::ActivityServiceTrait,
            holdings_service: dyn wealthfolio_core::portfolio::holdings::HoldingsServiceTrait,
            valuation_service: dyn wealthfolio_core::portfolio::valuation::ValuationServiceTrait,
            goal_service: dyn wealthfolio_core::goals::GoalServiceTrait,
            settings_service: dyn wealthfolio_core::settings::SettingsServiceTrait,
            quote_service: dyn wealthfolio_core::quotes::QuoteServiceTrait,
            asset_service: dyn wealthfolio_core::assets::AssetServiceTrait,
            allocation_service: dyn wealthfolio_core::portfolio::allocation::AllocationServiceTrait,
            performance_service: dyn wealthfolio_core::portfolio::performance::PerformanceServiceTrait,
            income_service: dyn wealthfolio_core::portfolio::income::IncomeServiceTrait,
            health_service: dyn wealthfolio_core::health::HealthServiceTrait,
            taxonomy_service: dyn wealthfolio_core::taxonomies::TaxonomyServiceTrait,
            portfolio_service: dyn wealthfolio_core::portfolios::PortfolioServiceTrait,
            net_worth_service: dyn wealthfolio_core::portfolio::net_worth::NetWorthServiceTrait,
            cash_activity_service: dyn wealthfolio_spending::cash_activities::CashActivityServiceTrait,
            categorization_rules_service: dyn wealthfolio_spending::categorization_rules::CategorizationRulesServiceTrait,
            budget_service: dyn wealthfolio_spending::budget::BudgetServiceTrait,
            spending_events_service: dyn wealthfolio_spending::events::EventsServiceTrait,
            spending_analytics_service: dyn wealthfolio_spending::analytics::AnalyticsServiceTrait,
            spending_insight_service: dyn wealthfolio_spending::insight::InsightServiceTrait,
            spending_settings_service: wealthfolio_spending::settings::SpendingSettingsService,
        );
    }

    #[tokio::test]
    async fn reads_every_account_with_its_latent_tax_and_the_household_totals() {
        let out = GetEnvelopeTaxAndFees
            .call(Arc::new(Env), json!({}))
            .await
            .unwrap()
            .content;
        assert_eq!(out["currency"], "EUR");
        assert_eq!(out["accounts"].as_array().unwrap().len(), 2);
        let pea = &out["accounts"][0];
        assert_eq!(pea["envelopeType"], "PEA");
        assert_eq!(pea["tax"]["total"], json!(3140.0));
        assert_eq!(pea["tax"]["nextMilestone"]["decrease"], json!(1280.0));
        assert_eq!(out["totals"]["latentTax"], json!(4710.0));
        assert!(out["note"]
            .as_str()
            .unwrap()
            .contains("Not tax or investment advice"));
    }

    #[tokio::test]
    async fn one_account_and_a_return_assumption() {
        let out = GetEnvelopeTaxAndFees
            .call(
                Arc::new(Env),
                json!({"accountId":"cto","assumedReturnPct":3}),
            )
            .await
            .unwrap()
            .content;
        assert_eq!(out["accounts"].as_array().unwrap().len(), 1);
        assert_eq!(out["accounts"][0]["tax"]["total"], json!(1570.0));
        assert_eq!(out["settings"]["assumedReturnPct"], json!(3.0));
        // Totals stay the household's.
        assert_eq!(out["totals"]["latentTax"], json!(4710.0));

        let missing = GetEnvelopeTaxAndFees
            .call(Arc::new(Env), json!({"accountId":"nope"}))
            .await;
        assert!(missing.is_err());
        let unknown_field = GetEnvelopeTaxAndFees
            .call(Arc::new(Env), json!({"household":"COUPLE"}))
            .await;
        assert!(unknown_field.is_err());
    }

    #[tokio::test]
    async fn an_account_keeps_its_fee_lines_when_others_cost_more() {
        let all = GetEnvelopeTaxAndFees
            .call(Arc::new(Env), json!({}))
            .await
            .unwrap()
            .content;
        assert_eq!(all["feeLines"].as_array().unwrap().len(), FEE_LINES);
        let cto = GetEnvelopeTaxAndFees
            .call(Arc::new(Env), json!({"accountId":"cto"}))
            .await
            .unwrap()
            .content;
        let lines = cto["feeLines"].as_array().unwrap();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0]["assetId"], "cto-fund");
    }

    #[test]
    fn a_failure_of_the_app_is_not_a_wrong_input() {
        use wealthfolio_core::errors::ValidationError;
        assert!(matches!(
            tool_error(wealthfolio_core::Error::Validation(
                ValidationError::InvalidInput("assumed return".into())
            )),
            AgentToolError::InvalidInput(_)
        ));
        assert!(matches!(
            tool_error(wealthfolio_core::Error::Asset("boom".into())),
            AgentToolError::ExecutionFailed(_)
        ));
    }
}
