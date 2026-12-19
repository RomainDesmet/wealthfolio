//! Goals tool - fetch investment goals with their status and required return.

use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::constants::MAX_GOALS;
use crate::env::AgentEnvironment;
use crate::scope::AgentScope;
use crate::tool::{AgentTool, AgentToolAccess, AgentToolError, AgentToolResult};

/// Arguments for the get_goals tool (no required args).
#[derive(Debug, Default, Deserialize)]
pub struct GetGoalsArgs {}

/// DTO for goal data in tool output.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalDto {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub target_amount: f64,
    pub current_amount: f64,
    pub progress_percent: f64,
    pub deadline: Option<String>,
    pub is_achieved: bool,
    /// retirement, emergency_fund, home, education, project, custom_save_up.
    pub goal_type: String,
    /// reached, ahead, on_track, compromised or undetermined.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// Why: projected_share, no_target_date, past_due, success_probability, plan_to_fix…
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_reason: Option<String>,
    /// Projected share of the target at the target date (1.0 = 100 %).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub projected_ratio: Option<f64>,
    /// Retirement: share of simulated markets in which the plan succeeds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub success_probability: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub monthly_contribution: Option<f64>,
    /// The return the plan assumes (0.03 = 3 % a year).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assumed_annual_return: Option<f64>,
    /// already_reached, rate, contributions_suffice, impossible, past_date, no_target_date,
    /// negative_value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required_return_kind: Option<String>,
    /// The annual return needed to reach the target on time with the planned contributions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required_annual_return: Option<f64>,
    /// The monthly contribution that reaches the target on time at the assumed return.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required_monthly_contribution: Option<f64>,
    /// Emergency fund: the months of spending its target covers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reserve_months: Option<f64>,
}

/// Output envelope for goals tool.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GetGoalsOutput {
    pub goals: Vec<GoalDto>,
    pub count: usize,
    pub total_target: f64,
    pub total_current: f64,
    pub achieved_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub truncated: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_count: Option<usize>,
}

/// Tool to get investment goals with progress.
pub struct GetGoals;

#[async_trait::async_trait]
impl AgentTool for GetGoals {
    fn name(&self) -> &'static str {
        "get_goals"
    }

    fn description(&self) -> &'static str {
        "Get financial goals with current progress. Returns each goal's type, title, target amount, current amount, progress percentage and deadline, its status (reached, ahead, on_track, compromised, undetermined) and why, the annual return needed to reach the target on time with the planned contributions, and the monthly contribution needed at the assumed return. Emergency funds also return the months of spending their target covers. Read-only."
    }

    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {},
            "required": []
        })
    }

    fn required_scopes(&self) -> &'static [AgentScope] {
        &[AgentScope::FinancialPlanningRead]
    }

    fn access_level(&self) -> AgentToolAccess {
        AgentToolAccess::Read
    }

    async fn call(
        &self,
        env: Arc<dyn AgentEnvironment>,
        args: serde_json::Value,
    ) -> Result<AgentToolResult, AgentToolError> {
        let _args: GetGoalsArgs = serde_json::from_value(args)?;

        // Fetch goals
        let goals = env
            .goal_service()
            .get_goals()
            .map_err(|e| AgentToolError::ExecutionFailed(e.to_string()))?;

        let original_count = goals.len();
        // Best effort: the goals still list when a funding account's value is missing.
        let insights = match env.goal_service().compute_goals_insights().await {
            Ok(insights) => insights.goals,
            Err(error) => {
                log::warn!("Goal insights unavailable for the goals tool: {error}");
                Vec::new()
            }
        };
        let insight_of = |id: &str| insights.iter().find(|insight| insight.goal_id == id);
        let enum_name = |value: serde_json::Value| value.as_str().map(str::to_string);

        // Convert to DTOs using persisted summary fields
        let goals_dto: Vec<GoalDto> = goals
            .into_iter()
            .take(MAX_GOALS)
            .map(|g| {
                let target = g.summary_target_amount.or(g.target_amount).unwrap_or(0.0);
                let current_amount = g.summary_current_value.unwrap_or(0.0);
                let progress_percent = g.summary_progress.unwrap_or(0.0) * 100.0;
                let insight = insight_of(&g.id);
                let json = |value: Option<serde_json::Value>| value.and_then(enum_name);

                GoalDto {
                    is_achieved: g.status_lifecycle == "achieved",
                    goal_type: g.goal_type,
                    status: json(insight.and_then(|i| serde_json::to_value(i.status).ok())),
                    status_reason: json(
                        insight.and_then(|i| serde_json::to_value(i.status_reason).ok()),
                    ),
                    projected_ratio: insight.and_then(|i| i.projected_ratio),
                    success_probability: insight.and_then(|i| i.success_probability),
                    monthly_contribution: insight.and_then(|i| i.monthly_contribution),
                    assumed_annual_return: insight.and_then(|i| i.assumed_annual_return),
                    required_return_kind: json(
                        insight.and_then(|i| serde_json::to_value(i.required_return.kind).ok()),
                    ),
                    required_annual_return: insight.and_then(|i| i.required_return.annual_rate),
                    required_monthly_contribution: insight
                        .and_then(|i| i.required_monthly_contribution),
                    reserve_months: insight.and_then(|i| i.reserve_months),
                    id: g.id,
                    title: g.title,
                    description: g.description,
                    target_amount: target,
                    current_amount,
                    progress_percent,
                    deadline: g.target_date,
                }
            })
            .collect();

        let returned_count = goals_dto.len();
        let truncated = original_count > returned_count;

        // Calculate totals
        let total_target: f64 = goals_dto.iter().map(|g| g.target_amount).sum();
        let total_current: f64 = goals_dto.iter().map(|g| g.current_amount).sum();
        let achieved_count = goals_dto.iter().filter(|g| g.is_achieved).count();

        let output = GetGoalsOutput {
            goals: goals_dto,
            count: returned_count,
            total_target,
            total_current,
            achieved_count,
            truncated: if truncated { Some(true) } else { None },
            original_count: if truncated {
                Some(original_count)
            } else {
                None
            },
        };
        Ok(AgentToolResult {
            content: serde_json::to_value(output)?,
        })
    }
}
