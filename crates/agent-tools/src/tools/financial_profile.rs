//! Financial profile tool: the Overview's profile and the Liabilities tab's debt ratio, as the
//! app shows them.

use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use wealthfolio_core::utils::time_utils::parse_user_timezone_or_default;

use crate::env::AgentEnvironment;
use crate::scope::AgentScope;
use crate::tool::{AgentTool, AgentToolAccess, AgentToolError, AgentToolResult};

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct GetFinancialProfileArgs {}

pub struct GetFinancialProfile;

fn execution_error(error: impl std::fmt::Display) -> AgentToolError {
    AgentToolError::ExecutionFailed(error.to_string())
}

#[async_trait::async_trait]
impl AgentTool for GetFinancialProfile {
    fn name(&self) -> &'static str {
        "get_financial_profile"
    }

    fn description(&self) -> &'static str {
        "The user's financial profile across all accounts, as the Overview's Profile card shows it, in the base currency. allocation: the asset classes held (equity, bonds, cash, crypto, real estate, other) as shares 0-1 of their total. risk: the portfolio's annualised volatility and maximum drawdown (negative) measured over the last twelve months. reserve: precautionary savings, the tracked spending accounts' cash divided by their average monthly spending over the last twelve complete months (monthsCovered). debt: the debt ratio, monthly loan payments (taxes and insurance paid with them included) divided by the average monthly income the Spending report counts on the tracked accounts over the last twelve complete months; ratio is 0-1, null when there are payments but no income; reference is the 35% ceiling (insurance included) the French Haut Conseil de stabilite financiere sets for new home loans, a reference banks use, not a verdict. Each loan lists its remaining capital, payment, monthly payment and end date. concentration: the invested lines as an equivalent number of equal lines (inverse Herfindahl). A section is null when its data is missing. Report figures as measured; give no investment, credit or tax advice."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {},
            "additionalProperties": false
        })
    }

    fn required_scopes(&self) -> &'static [AgentScope] {
        &[
            AgentScope::HoldingsRead,
            AgentScope::PerformanceRead,
            AgentScope::SpendingRead,
        ]
    }

    fn access_level(&self) -> AgentToolAccess {
        AgentToolAccess::Read
    }

    async fn call(
        &self,
        env: Arc<dyn AgentEnvironment>,
        args: Value,
    ) -> Result<AgentToolResult, AgentToolError> {
        let _: GetFinancialProfileArgs = serde_json::from_value(args)?;
        let service = env.financial_profile_service().ok_or_else(|| {
            AgentToolError::ExecutionFailed(
                "The financial profile is not available in this environment".to_string(),
            )
        })?;
        let settings = env
            .settings_service()
            .get_settings()
            .map_err(execution_error)?;
        let timezone = parse_user_timezone_or_default(&settings.timezone).to_string();
        let profile = service
            .profile(&timezone, &env.base_currency())
            .await
            .map_err(execution_error)?;
        Ok(AgentToolResult {
            content: serde_json::to_value(profile)?,
        })
    }
}
