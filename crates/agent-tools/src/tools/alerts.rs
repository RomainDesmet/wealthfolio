//! Alerts tool: the Health Center's alerts, as the Santé page shows them.

use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use wealthfolio_core::utils::time_utils::parse_user_timezone_or_default;

use crate::env::AgentEnvironment;
use crate::scope::AgentScope;
use crate::tool::{AgentTool, AgentToolAccess, AgentToolError, AgentToolResult};

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GetAlertsArgs {
    #[serde(default)]
    refresh: bool,
    #[serde(default)]
    include_dismissed: bool,
}

pub struct GetAlerts;

fn execution_error(error: impl std::fmt::Display) -> AgentToolError {
    AgentToolError::ExecutionFailed(error.to_string())
}

#[async_trait::async_trait]
impl AgentTool for GetAlerts {
    fn name(&self) -> &'static str {
        "get_alerts"
    }

    fn description(&self) -> &'static str {
        "The Health Center's alerts: figures worth a look, read from what the other screens compute. Kinds: low_balance (an account already under zero, or the everyday accounts already under the user's threshold: code `already_below`; the Treasury forecast takes an account under zero, or the everyday accounts under the threshold, within the horizon; `possibly_below` is the forecast range's low side only), unusual_spending (a category's last complete month above a multiple of its median month), large_debit (a debit of the last days far above the account's usual large debits, counted as the Spending report counts it, in the account's currency), goal_compromised (a savings goal whose status is Compromised; retirement goals are not checked), envelope_nearly_full (an envelope's versements ceiling, cumulative since opening, nearly or fully used: PEA, PEA-PME, PEL; for a PEA limited by its holder's PEA + PEA-PME ceiling the code starts with `shared_` and the figures are that ceiling's; balance ceilings such as a Livret A never alert; amounts in euros), concentration (one stock or crypto-asset held directly above a share of the invested portfolio; funds and ETFs never count as one line), stale_account (an account updated every month that has not been for weeks). Each alert has `severity` (ERROR | WARNING | INFO), `kind`, `code`, `subject`, `figure` with its `unit` (amount in `currency`, percent, days), an optional `reference` (threshold, median, usual amount, limit) in the same unit, optional `date` or `month`, the app `link` that shows it, and a plain `message`. Alerts are computed on demand and kept a few minutes, or until the data changes; pass `refresh: true` to compute them again. Dismissed alerts are left out unless `includeDismissed` is true. `unavailable` lists checks whose data failed to load. Report these as information, never as advice."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "refresh": {
                    "type": "boolean",
                    "description": "Compute the alerts again instead of reusing the ones computed in the last minutes. Default false."
                },
                "includeDismissed": {
                    "type": "boolean",
                    "description": "Also list the alerts the user dismissed. Default false."
                }
            },
            "additionalProperties": false
        })
    }

    fn required_scopes(&self) -> &'static [AgentScope] {
        &[
            AgentScope::HealthRead,
            AgentScope::AccountsRead,
            AgentScope::HoldingsRead,
            AgentScope::SpendingRead,
            AgentScope::FinancialPlanningRead,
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
        let args: GetAlertsArgs = serde_json::from_value(args)?;
        let service = env.alerts_service().ok_or_else(|| {
            AgentToolError::ExecutionFailed(
                "The alerts are not available in this environment".to_string(),
            )
        })?;
        let settings = env
            .settings_service()
            .get_settings()
            .map_err(execution_error)?;
        let timezone = parse_user_timezone_or_default(&settings.timezone).to_string();
        let report = service
            .report(&timezone, &env.base_currency(), args.refresh)
            .await
            .map_err(execution_error)?;
        let mut content = json!({
            "computedAt": report.computed_at,
            "baseCurrency": report.base_currency,
            "counts": report.counts,
            "alerts": report.alerts,
            "dismissedCount": report.dismissed.len(),
            "unavailable": report.unavailable,
        });
        if args.include_dismissed {
            content["dismissed"] = serde_json::to_value(&report.dismissed)?;
        }
        Ok(AgentToolResult { content })
    }
}
