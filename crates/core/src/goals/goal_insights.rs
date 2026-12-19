//! What each goal's numbers mean: its status with the reason behind it, the annual return
//! it needs, the monthly contribution it needs at the assumed return, and the next step
//! the numbers point to. Read-only: computed from the same overviews the goal pages show.
//!
//! The emergency fund (« Épargne de précaution ») is a savings goal whose target is a
//! number of months of spending: the Spending tab's average monthly spending, the figure
//! the Treasury tab divides the cash by for its months of reserve.

use async_trait::async_trait;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::errors::Result;
use crate::goals::goals_model::{AccountValuationMap, Goal};
use crate::goals::goals_traits::GoalServiceTrait;
use crate::planning::goal_status::{
    retirement_progress_status, solve_required_return, GoalProgressStatus, RequiredReturn,
    RequiredReturnKind,
};
use crate::planning::SaveUpOverview;
use crate::portfolio::fire::{
    compute_retirement_overview_with_mode, run_monte_carlo_with_mode_and_seed,
};

pub const GOAL_TYPE_RETIREMENT: &str = "retirement";
/// « Épargne de précaution »: a target in months of spending.
pub const GOAL_TYPE_EMERGENCY_FUND: &str = "emergency_fund";
/// « Projet »: a trip, a car, a wedding…
pub const GOAL_TYPE_PROJECT: &str = "project";
/// The plan setting holding an emergency fund's months of spending.
pub const RESERVE_MONTHS_SETTING: &str = "reserveMonths";
/// Months an emergency fund covers when its plan names none: the upper end of the usual 3 to 6.
pub const DEFAULT_RESERVE_MONTHS: f64 = 6.0;
pub const MIN_RESERVE_MONTHS: f64 = 1.0;
pub const MAX_RESERVE_MONTHS: f64 = 36.0;
/// Simulated markets behind a retirement plan's probability of success.
pub const INSIGHT_SIMULATIONS: u32 = 2_000;

/// The Spending tab's average monthly spending, as the Treasury tab computes it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthlySpendingReference {
    pub average_monthly_spending: f64,
    /// "YYYY-MM": the first and last complete months the average is taken over.
    pub average_from: Option<String>,
    pub average_to: Option<String>,
    pub currency: String,
}

/// Where the emergency fund's monthly spending comes from (the Treasury report).
#[async_trait]
pub trait GoalSpendingSource: Send + Sync {
    /// `None` when there is no complete month of spending to average.
    async fn monthly_spending(&self) -> Result<Option<MonthlySpendingReference>>;
}

/// Why the status is what it is; the client words it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalStatusReason {
    /// The funded value covers the target.
    Reached,
    /// The goal was marked achieved: its value is frozen.
    MarkedAchieved,
    /// `projected_ratio` of the target is projected on the target date.
    ProjectedShare,
    /// No target date: the projection reaches the target on `projected_completion_date`.
    CompletionDate,
    /// No target date, and the projection never reaches the target.
    NeverReached,
    /// The target date has passed without reaching the target.
    PastDue,
    /// Retirement: the plan succeeds in `success_probability` of the simulations.
    SuccessProbability,
    NoTarget,
    NoPlan,
    /// A funding account's value is unavailable (missing price or exchange rate).
    ValuationUnavailable,
}

/// What the numbers point to, worded by the client as information, never as advice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalNextStep {
    /// Reached while still active: marking it achieved freezes its value.
    MarkAchieved,
    /// No account funds the goal yet.
    LinkAccounts,
    SetTargetAmount,
    SetTargetDate,
    /// The date passed: moving it or changing the amount recomputes the status.
    PastDue,
    /// `required_monthly_contribution` reaches the target on time at the assumed return.
    RaiseMonthly,
    /// The current pace reaches the target (on `projected_completion_date`).
    KeepPace,
    /// Retirement: the scenarios and levers are in the plan.
    OpenRetirementPlan,
    /// A funding account's value is missing.
    CheckValuations,
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalInsight {
    pub goal_id: String,
    pub goal_type: String,
    pub status: GoalProgressStatus,
    pub status_reason: GoalStatusReason,
    pub projected_ratio: Option<f64>,
    pub success_probability: Option<f64>,
    /// Retirement: the age the simulations must last to.
    pub planning_horizon_age: Option<u32>,
    pub current_value: Option<f64>,
    pub target_amount: Option<f64>,
    pub target_date: Option<String>,
    pub projected_completion_date: Option<String>,
    pub monthly_contribution: Option<f64>,
    pub assumed_annual_return: Option<f64>,
    pub required_return: RequiredReturn,
    pub required_monthly_contribution: Option<f64>,
    /// Emergency fund: the months of spending the target covers.
    pub reserve_months: Option<f64>,
    pub next_step: GoalNextStep,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalsInsights {
    pub monthly_spending: Option<MonthlySpendingReference>,
    /// Active and achieved goals; archived ones are left out.
    pub goals: Vec<GoalInsight>,
}

/// The months of spending an emergency fund's plan targets, within bounds.
pub fn reserve_months_from_settings(settings_json: &str) -> Option<f64> {
    serde_json::from_str::<serde_json::Value>(settings_json)
        .ok()?
        .get(RESERVE_MONTHS_SETTING)?
        .as_f64()
        .filter(|months| months.is_finite())
        .map(|months| months.clamp(MIN_RESERVE_MONTHS, MAX_RESERVE_MONTHS))
}

/// The months an emergency fund's plan covers, [`DEFAULT_RESERVE_MONTHS`] when it names none.
pub fn emergency_fund_months(settings_json: Option<&str>) -> f64 {
    settings_json
        .and_then(reserve_months_from_settings)
        .unwrap_or(DEFAULT_RESERVE_MONTHS)
}

/// An emergency fund's target: its months times the average monthly spending, rounded to
/// the cent. `None` without spending to multiply.
pub fn emergency_fund_target(
    reserve_months: f64,
    spending: Option<&MonthlySpendingReference>,
) -> Option<f64> {
    let monthly = spending?.average_monthly_spending;
    (monthly.is_finite() && monthly > 0.0)
        .then(|| (reserve_months * monthly * 100.0).round() / 100.0)
}

fn plan_number(settings_json: &str, key: &str) -> Option<f64> {
    serde_json::from_str::<serde_json::Value>(settings_json)
        .ok()?
        .get(key)?
        .as_f64()
        .filter(|v| v.is_finite())
}

fn blank_insight(goal: &Goal, status: GoalProgressStatus, reason: GoalStatusReason) -> GoalInsight {
    GoalInsight {
        goal_id: goal.id.clone(),
        goal_type: goal.goal_type.clone(),
        status,
        status_reason: reason,
        projected_ratio: None,
        success_probability: None,
        planning_horizon_age: None,
        current_value: goal.summary_current_value,
        target_amount: goal.summary_target_amount.or(goal.target_amount),
        target_date: goal.target_date.clone(),
        projected_completion_date: goal.projected_completion_date.clone(),
        monthly_contribution: None,
        assumed_annual_return: None,
        required_return: RequiredReturn::of(RequiredReturnKind::NotApplicable),
        required_monthly_contribution: None,
        reserve_months: None,
        next_step: GoalNextStep::None,
    }
}

/// A savings goal's insight from its overview (the one its detail page shows).
pub fn save_up_insight(
    goal: &Goal,
    overview: &SaveUpOverview,
    monthly_contribution: f64,
    assumed_annual_return: f64,
    has_funding: bool,
    as_of: NaiveDate,
) -> GoalInsight {
    let mut insight = blank_insight(goal, overview.status, GoalStatusReason::ProjectedShare);
    insight.current_value = Some(overview.current_value);
    insight.target_amount = Some(overview.target_amount);
    insight.projected_ratio = overview.projected_ratio;
    insight.projected_completion_date = overview.projected_completion_date.clone();
    insight.monthly_contribution = Some(monthly_contribution);
    insight.assumed_annual_return = Some(assumed_annual_return);
    insight.required_return = overview.required_annual_return;

    let target_date = goal
        .target_date
        .as_deref()
        .and_then(|date| date.get(..10))
        .and_then(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d").ok());
    let past_due = target_date.is_some_and(|date| date <= as_of);
    insight.required_monthly_contribution = target_date
        .filter(|_| !past_due)
        .map(|_| overview.required_monthly_contribution);

    insight.status_reason = match overview.status {
        GoalProgressStatus::Undetermined => GoalStatusReason::NoTarget,
        GoalProgressStatus::Reached => GoalStatusReason::Reached,
        _ if past_due => GoalStatusReason::PastDue,
        _ if target_date.is_some() => GoalStatusReason::ProjectedShare,
        _ if overview.projected_completion_date.is_some() => GoalStatusReason::CompletionDate,
        _ => GoalStatusReason::NeverReached,
    };
    insight.next_step = match overview.status {
        GoalProgressStatus::Undetermined => GoalNextStep::SetTargetAmount,
        GoalProgressStatus::Reached if goal.status_lifecycle == "active" => {
            GoalNextStep::MarkAchieved
        }
        GoalProgressStatus::Reached => GoalNextStep::None,
        _ if !has_funding => GoalNextStep::LinkAccounts,
        _ if past_due => GoalNextStep::PastDue,
        _ if target_date.is_none() => GoalNextStep::SetTargetDate,
        GoalProgressStatus::Compromised => GoalNextStep::RaiseMonthly,
        _ => GoalNextStep::KeepPace,
    };
    insight
}

/// The pre-retirement return at which the plan is funded at the goal age.
fn retirement_required_return(
    prepared: &crate::goals::PreparedRetirementSimulationInput,
    as_of: NaiveDate,
) -> RequiredReturn {
    let reaches = |rate: f64| {
        let mut plan = prepared.plan.clone();
        plan.investment.pre_retirement_annual_return = rate;
        compute_retirement_overview_with_mode(
            &plan,
            prepared.current_portfolio,
            prepared.planner_mode,
            as_of,
        )
        .funded_at_goal_age
    };
    solve_required_return(reaches)
}

async fn retirement_insight<S: GoalServiceTrait + ?Sized>(
    service: &S,
    goal: &Goal,
    valuations: &AccountValuationMap,
    as_of: NaiveDate,
) -> Result<GoalInsight> {
    let Some(_) = service.get_goal_plan(&goal.id)? else {
        let mut insight = blank_insight(
            goal,
            GoalProgressStatus::Undetermined,
            GoalStatusReason::NoPlan,
        );
        insight.next_step = GoalNextStep::OpenRetirementPlan;
        return Ok(insight);
    };
    let prepared = service
        .prepare_retirement_simulation_input(&goal.id, valuations)
        .await?;
    let overview = service
        .compute_retirement_overview(&goal.id, valuations)
        .await?;
    let achieved = overview.status == "achieved";
    let simulations = run_monte_carlo_with_mode_and_seed(
        &prepared.plan,
        prepared.current_portfolio,
        INSIGHT_SIMULATIONS,
        prepared.planner_mode,
        None,
    );
    let status = retirement_progress_status(achieved, simulations.success_rate);
    let mut insight = blank_insight(goal, status, GoalStatusReason::SuccessProbability);
    insight.success_probability = Some(simulations.success_rate);
    insight.planning_horizon_age = Some(prepared.plan.personal.planning_horizon_age);
    insight.current_value = Some(prepared.current_portfolio);
    insight.target_amount = overview
        .required_capital_reachable
        .then_some(overview.required_capital_at_goal_age);
    insight.projected_ratio = insight
        .target_amount
        .filter(|target| *target > 0.0)
        .map(|target| overview.portfolio_at_goal_age / target);
    let monthly = prepared.plan.investment.monthly_contribution;
    insight.monthly_contribution = Some(monthly);
    insight.assumed_annual_return = Some(prepared.plan.investment.pre_retirement_annual_return);
    insight.required_monthly_contribution =
        Some(monthly + overview.required_additional_monthly_contribution.max(0.0));
    insight.required_return = if achieved {
        RequiredReturn::of(RequiredReturnKind::AlreadyReached)
    } else {
        retirement_required_return(&prepared, as_of)
    };
    if achieved {
        insight.status_reason = GoalStatusReason::Reached;
    }
    insight.next_step = match status {
        GoalProgressStatus::Reached => GoalNextStep::None,
        GoalProgressStatus::Compromised
            if overview.required_additional_monthly_contribution > 0.5 =>
        {
            GoalNextStep::RaiseMonthly
        }
        _ => GoalNextStep::OpenRetirementPlan,
    };
    Ok(insight)
}

async fn savings_insight<S: GoalServiceTrait + ?Sized>(
    service: &S,
    goal: &Goal,
    valuations: &AccountValuationMap,
    as_of: NaiveDate,
) -> Result<GoalInsight> {
    let overview = service
        .compute_save_up_overview(&goal.id, valuations)
        .await?;
    let settings = service
        .get_goal_plan(&goal.id)?
        .map(|plan| plan.settings_json)
        .unwrap_or_default();
    let monthly = plan_number(&settings, "monthlyContribution")
        .filter(|v| *v > 0.0)
        .unwrap_or(0.0);
    let assumed = plan_number(&settings, "expectedAnnualReturn")
        .unwrap_or(crate::planning::DEFAULT_SAVE_UP_ANNUAL_RETURN);
    let has_funding = service
        .get_goal_funding(&goal.id)?
        .iter()
        .any(|rule| rule.share_percent > 0.0);
    let mut insight = save_up_insight(goal, &overview, monthly, assumed, has_funding, as_of);
    if goal.goal_type == GOAL_TYPE_EMERGENCY_FUND {
        insight.reserve_months = Some(emergency_fund_months(Some(&settings)));
    }
    Ok(insight)
}

/// Every active and achieved goal's insight, in the goal list's order.
pub async fn compute_goals_insights<S: GoalServiceTrait + ?Sized>(
    service: &S,
    as_of: NaiveDate,
) -> Result<GoalsInsights> {
    let goals: Vec<Goal> = service
        .get_goals()?
        .into_iter()
        .filter(|goal| goal.status_lifecycle != "archived")
        .collect();
    let monthly_spending = match service.monthly_spending_reference().await {
        Ok(spending) => spending,
        Err(error) => {
            log::warn!(
                "Monthly spending unavailable for goal insights ({})",
                crate::goals::summary_refresh_error_kind(&error)
            );
            None
        }
    };
    if goals.is_empty() {
        return Ok(GoalsInsights {
            monthly_spending,
            goals: vec![],
        });
    }
    let valuations = service.current_valuation_map().await;
    let mut insights = Vec::with_capacity(goals.len());
    for goal in &goals {
        let computed = match &valuations {
            Ok(valuations) if goal.goal_type == GOAL_TYPE_RETIREMENT => {
                retirement_insight(service, goal, valuations, as_of).await
            }
            Ok(valuations) => savings_insight(service, goal, valuations, as_of).await,
            Err(_) => Err(crate::errors::Error::Unexpected(
                "Goal valuations are unavailable".into(),
            )),
        };
        let mut insight = computed.unwrap_or_else(|error| {
            log::warn!(
                "Goal insight unavailable for {} ({})",
                goal.id,
                crate::goals::summary_refresh_error_kind(&error)
            );
            let mut insight = blank_insight(
                goal,
                GoalProgressStatus::Undetermined,
                GoalStatusReason::ValuationUnavailable,
            );
            insight.next_step = GoalNextStep::CheckValuations;
            insight
        });
        if goal.status_lifecycle == "achieved" {
            insight.status = GoalProgressStatus::Reached;
            insight.status_reason = GoalStatusReason::MarkedAchieved;
            insight.required_return = RequiredReturn::of(RequiredReturnKind::AlreadyReached);
            insight.next_step = GoalNextStep::None;
        }
        insights.push(insight);
    }
    Ok(GoalsInsights {
        monthly_spending,
        goals: insights,
    })
}

/// Goal id → insight, for callers that decorate a goal list.
pub fn insights_by_goal(insights: &GoalsInsights) -> HashMap<&str, &GoalInsight> {
    insights
        .goals
        .iter()
        .map(|insight| (insight.goal_id.as_str(), insight))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spending(monthly: f64) -> MonthlySpendingReference {
        MonthlySpendingReference {
            average_monthly_spending: monthly,
            average_from: Some("2025-12".into()),
            average_to: Some("2026-11".into()),
            currency: "EUR".into(),
        }
    }

    const AS_OF: NaiveDate = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();

    fn goal(lifecycle: &str, target_date: Option<&str>) -> Goal {
        Goal {
            id: "goal-1".into(),
            goal_type: GOAL_TYPE_PROJECT.into(),
            title: "Trip".into(),
            description: None,
            target_amount: Some(10_000.0),
            status_lifecycle: lifecycle.into(),
            status_health: "not_applicable".into(),
            priority: 0,
            cover_image_key: None,
            currency: Some("EUR".into()),
            start_date: None,
            target_date: target_date.map(str::to_string),
            summary_current_value: None,
            summary_progress: None,
            projected_completion_date: None,
            projected_value_at_target_date: None,
            created_at: "2026-01-01".into(),
            updated_at: "2026-01-01".into(),
            summary_target_amount: None,
        }
    }

    fn insight_for(goal: &Goal, current: f64, monthly: f64, has_funding: bool) -> GoalInsight {
        let input = crate::planning::SaveUpInput {
            current_value: current,
            target_amount: goal.target_amount.unwrap_or(0.0),
            target_date: goal.target_date.clone(),
            monthly_contribution: monthly,
            expected_annual_return: 0.02,
        };
        let overview = crate::planning::compute_save_up_overview(&input, AS_OF);
        save_up_insight(goal, &overview, monthly, 0.02, has_funding, AS_OF)
    }

    #[test]
    fn a_short_goal_needs_a_larger_monthly_contribution() {
        let insight = insight_for(&goal("active", Some("2027-01-01")), 2_000.0, 300.0, true);
        assert_eq!(insight.status, GoalProgressStatus::Compromised);
        assert_eq!(insight.status_reason, GoalStatusReason::ProjectedShare);
        assert_eq!(insight.next_step, GoalNextStep::RaiseMonthly);
        let required = insight.required_monthly_contribution.unwrap();
        assert!(required > 300.0, "required {required}");
        let ratio = insight.projected_ratio.unwrap();
        assert!(ratio > 0.5 && ratio < 1.0, "ratio {ratio}");
    }

    #[test]
    fn next_steps_for_reached_unfunded_undated_and_past_goals() {
        let reached = insight_for(&goal("active", Some("2027-01-01")), 12_000.0, 0.0, true);
        assert_eq!(reached.status, GoalProgressStatus::Reached);
        assert_eq!(reached.next_step, GoalNextStep::MarkAchieved);
        assert_eq!(
            reached.required_return.kind,
            RequiredReturnKind::AlreadyReached
        );

        let unfunded = insight_for(&goal("active", Some("2027-01-01")), 0.0, 100.0, false);
        assert_eq!(unfunded.next_step, GoalNextStep::LinkAccounts);

        let undated = insight_for(&goal("active", None), 2_000.0, 500.0, true);
        assert_eq!(undated.status, GoalProgressStatus::OnTrack);
        assert_eq!(undated.status_reason, GoalStatusReason::CompletionDate);
        assert_eq!(undated.next_step, GoalNextStep::SetTargetDate);
        assert_eq!(undated.required_monthly_contribution, None);

        let never = insight_for(&goal("active", None), 2_000.0, 0.0, true);
        assert_eq!(never.status, GoalProgressStatus::Compromised);
        assert_eq!(never.status_reason, GoalStatusReason::NeverReached);

        let past = insight_for(&goal("active", Some("2025-06-01")), 2_000.0, 500.0, true);
        assert_eq!(past.status, GoalProgressStatus::Compromised);
        assert_eq!(past.status_reason, GoalStatusReason::PastDue);
        assert_eq!(past.next_step, GoalNextStep::PastDue);
        assert_eq!(past.required_return.kind, RequiredReturnKind::PastDate);
        assert_eq!(past.required_monthly_contribution, None);

        let comfortable = insight_for(&goal("active", Some("2030-01-01")), 9_000.0, 200.0, true);
        assert_eq!(comfortable.status, GoalProgressStatus::Ahead);
        assert_eq!(comfortable.next_step, GoalNextStep::KeepPace);
        assert_eq!(
            comfortable.required_return.kind,
            RequiredReturnKind::ContributionsSuffice
        );
    }

    #[test]
    fn emergency_fund_target_is_months_times_the_treasury_spending() {
        assert_eq!(
            emergency_fund_target(6.0, Some(&spending(1_850.255))),
            Some(11_101.53)
        );
        assert_eq!(emergency_fund_target(3.0, Some(&spending(0.0))), None);
        assert_eq!(emergency_fund_target(3.0, None), None);
    }

    #[test]
    fn reserve_months_are_read_from_the_plan_and_bounded() {
        assert_eq!(
            reserve_months_from_settings(r#"{"monthlyContribution":100,"reserveMonths":4.5}"#),
            Some(4.5)
        );
        assert_eq!(
            reserve_months_from_settings(r#"{"reserveMonths":120}"#),
            Some(MAX_RESERVE_MONTHS)
        );
        assert_eq!(
            reserve_months_from_settings(r#"{"reserveMonths":0}"#),
            Some(MIN_RESERVE_MONTHS)
        );
        assert_eq!(
            reserve_months_from_settings(r#"{"monthlyContribution":100}"#),
            None
        );
        assert_eq!(reserve_months_from_settings("not json"), None);
        assert_eq!(
            emergency_fund_months(Some(r#"{"monthlyContribution":100}"#)),
            6.0
        );
        assert_eq!(emergency_fund_months(None), 6.0);
        assert_eq!(emergency_fund_months(Some(r#"{"reserveMonths":3}"#)), 3.0);
    }
}
