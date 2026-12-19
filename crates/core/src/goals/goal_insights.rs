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
use std::collections::BTreeMap;

use crate::errors::{Error, Result};
use crate::goals::goals_model::{AccountValuationMap, Goal};
use crate::goals::goals_traits::GoalServiceTrait;
use crate::goals::PreparedRetirementSimulationInput;
use crate::planning::goal_status::{
    retirement_progress_status, solve_required_return, GoalProgressStatus, RequiredReturn,
    RequiredReturnKind,
};
use crate::planning::retirement::engine::{
    project_retirement_with_mode_cached, required_capital_for, RequiredCapitalCache,
};
use crate::planning::retirement::{RetirementPlan, RetirementTimingMode};
use crate::planning::{SaveUpOverview, DEFAULT_SAVE_UP_ANNUAL_RETURN};
use crate::portfolio::fire::{
    compute_retirement_overview_with_mode, run_monte_carlo_with_mode_and_seed,
};

pub const GOAL_TYPE_RETIREMENT: &str = "retirement";
/// « Épargne de précaution »: a target in months of spending.
pub const GOAL_TYPE_EMERGENCY_FUND: &str = "emergency_fund";
/// The annual return a savings plan assumes until it names one, by goal type: prudent for
/// short horizons and capital-guaranteed savings, higher for long ones. The one source the
/// computations, the plan editor and the creation page all read.
pub const DEFAULT_ANNUAL_RETURNS: [(&str, f64); 5] = [
    (GOAL_TYPE_EMERGENCY_FUND, 0.02),
    ("project", 0.02),
    ("home", 0.03),
    ("education", 0.04),
    ("custom_save_up", DEFAULT_SAVE_UP_ANNUAL_RETURN),
];
/// The plan setting holding an emergency fund's months of spending.
pub const RESERVE_MONTHS_SETTING: &str = "reserveMonths";
/// Months an emergency fund covers when its plan names none: the upper end of the usual 3 to 6.
pub const DEFAULT_RESERVE_MONTHS: f64 = 6.0;
pub const MIN_RESERVE_MONTHS: f64 = 1.0;
pub const MAX_RESERVE_MONTHS: f64 = 36.0;
/// Simulated markets behind a retirement plan's probability of success: the Risk Lab's
/// default. Drawn with the plan's own seed, as the Risk Lab's are, so both show the same
/// probability.
pub const RETIREMENT_SIMULATIONS: u32 = 5_000;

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
    /// No target date: there is no pace to judge until one is set.
    NoTargetDate,
    /// The target date has passed without reaching the target.
    PastDue,
    /// Retirement: the plan succeeds in `success_probability` of the simulations.
    SuccessProbability,
    NoTarget,
    NoPlan,
    /// A funding account's value is unavailable (missing price or exchange rate).
    ValuationUnavailable,
    /// The goal's plan holds a value the computation rejects (out of range, unreadable).
    PlanToFix,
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
    /// Opening the plan and saving it again with valid values recomputes the goal.
    FixPlan,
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

/// What a new or edited goal starts from: the spending an emergency fund is sized on and
/// the return each type of savings plan assumes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalDefaults {
    pub monthly_spending: Option<MonthlySpendingReference>,
    /// Goal type → the annual return its savings plan assumes until it names one.
    pub annual_returns: BTreeMap<String, f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalsInsights {
    #[serde(flatten)]
    pub defaults: GoalDefaults,
    /// Active and achieved goals; archived ones are left out.
    pub goals: Vec<GoalInsight>,
}

/// The annual return a savings goal of this type assumes until its plan names one.
pub fn default_annual_return(goal_type: &str) -> f64 {
    DEFAULT_ANNUAL_RETURNS
        .iter()
        .find(|(kind, _)| *kind == goal_type)
        .map_or(DEFAULT_SAVE_UP_ANNUAL_RETURN, |(_, rate)| *rate)
}

/// The plan's expected return, or its goal type's default.
pub fn plan_annual_return(goal_type: &str, settings_json: Option<&str>) -> f64 {
    settings_json
        .and_then(|settings| plan_number(settings, "expectedAnnualReturn"))
        .unwrap_or_else(|| default_annual_return(goal_type))
}

/// The Spending tab's average month, `None` when it cannot be read (logged, never fatal:
/// an emergency fund then keeps the target last saved).
pub async fn monthly_spending_or_none<S: GoalServiceTrait + ?Sized>(
    service: &S,
) -> Option<MonthlySpendingReference> {
    service
        .monthly_spending_reference()
        .await
        .unwrap_or_else(|error| {
            log::warn!(
                "Monthly spending unavailable for goals ({})",
                crate::goals::summary_refresh_error_kind(&error)
            );
            None
        })
}

/// The creation page's figures: one Treasury report, nothing per goal.
pub async fn compute_goal_defaults<S: GoalServiceTrait + ?Sized>(service: &S) -> GoalDefaults {
    GoalDefaults {
        monthly_spending: monthly_spending_or_none(service).await,
        annual_returns: DEFAULT_ANNUAL_RETURNS
            .iter()
            .map(|(kind, rate)| (kind.to_string(), *rate))
            .collect(),
    }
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
    // Today's target date has not passed: the same rule as the savings contributions the
    // retirement plan counts.
    let past_due = target_date.is_some_and(|date| date < as_of);
    insight.required_monthly_contribution = target_date
        .filter(|_| !past_due)
        .map(|_| overview.required_monthly_contribution);
    let has_target = overview.target_amount > 0.0;

    insight.status_reason = match overview.status {
        GoalProgressStatus::Reached => GoalStatusReason::Reached,
        _ if !has_target => GoalStatusReason::NoTarget,
        _ if target_date.is_none() => GoalStatusReason::NoTargetDate,
        _ if past_due => GoalStatusReason::PastDue,
        _ => GoalStatusReason::ProjectedShare,
    };
    insight.next_step = match overview.status {
        GoalProgressStatus::Reached if goal.status_lifecycle == "active" => {
            GoalNextStep::MarkAchieved
        }
        GoalProgressStatus::Reached => GoalNextStep::None,
        _ if !has_target => GoalNextStep::SetTargetAmount,
        _ if !has_funding => GoalNextStep::LinkAccounts,
        _ if target_date.is_none() => GoalNextStep::SetTargetDate,
        _ if past_due => GoalNextStep::PastDue,
        GoalProgressStatus::Compromised => GoalNextStep::RaiseMonthly,
        _ => GoalNextStep::KeepPace,
    };
    insight
}

/// The plan is funded at the goal age: the projected portfolio covers the capital the
/// retirement needs, as the overview and the Risk Lab judge it. One projection and one
/// required capital, without the overview's other searches.
pub(crate) fn funded_at_goal_age(
    plan: &RetirementPlan,
    current_portfolio: f64,
    mode: RetirementTimingMode,
    as_of: NaiveDate,
) -> bool {
    let goal_age = plan.personal.target_retirement_age;
    let mut cache = RequiredCapitalCache::new();
    let Some(required) = required_capital_for(plan, goal_age, &mut cache) else {
        return false;
    };
    project_retirement_with_mode_cached(plan, current_portfolio, mode, &mut cache, as_of)
        .year_by_year
        .iter()
        .find(|snapshot| snapshot.age == goal_age)
        .is_some_and(|snapshot| snapshot.portfolio_value >= required)
}

/// The pre-retirement return at which the plan is funded at the goal age.
fn retirement_required_return(
    prepared: &PreparedRetirementSimulationInput,
    as_of: NaiveDate,
) -> RequiredReturn {
    if prepared.current_portfolio < 0.0 {
        return RequiredReturn::of(RequiredReturnKind::NegativeValue);
    }
    let plan = std::cell::RefCell::new(prepared.plan.clone());
    solve_required_return(|rate| {
        let mut plan = plan.borrow_mut();
        plan.investment.pre_retirement_annual_return = rate;
        funded_at_goal_age(
            &plan,
            prepared.current_portfolio,
            prepared.planner_mode,
            as_of,
        )
    })
}

/// A retirement plan's insight from its prepared input. CPU-bound (the overview, the
/// simulations and the required return): callers run it off the async runtime.
pub(crate) fn retirement_insight_from(
    goal: &Goal,
    prepared: &PreparedRetirementSimulationInput,
    as_of: NaiveDate,
) -> GoalInsight {
    let overview = compute_retirement_overview_with_mode(
        &prepared.plan,
        prepared.current_portfolio,
        prepared.planner_mode,
        as_of,
    );
    let achieved = overview.status == "achieved";
    let mut insight = blank_insight(goal, GoalProgressStatus::Reached, GoalStatusReason::Reached);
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
    if achieved {
        // Funded already: no simulation or search to run.
        insight.required_return = RequiredReturn::of(RequiredReturnKind::AlreadyReached);
        return insight;
    }
    let simulations = run_monte_carlo_with_mode_and_seed(
        &prepared.plan,
        prepared.current_portfolio,
        RETIREMENT_SIMULATIONS,
        prepared.planner_mode,
        None,
    );
    let status = retirement_progress_status(false, simulations.success_rate);
    insight.status = status;
    insight.status_reason = GoalStatusReason::SuccessProbability;
    insight.success_probability = Some(simulations.success_rate);
    insight.required_return = retirement_required_return(prepared, as_of);
    insight.next_step = match status {
        GoalProgressStatus::Compromised
            if overview.required_additional_monthly_contribution > 0.5 =>
        {
            GoalNextStep::RaiseMonthly
        }
        _ => GoalNextStep::OpenRetirementPlan,
    };
    insight
}

pub(crate) async fn retirement_insight<S: GoalServiceTrait + ?Sized>(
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
    let goal = goal.clone();
    tokio::task::spawn_blocking(move || retirement_insight_from(&goal, &prepared, as_of))
        .await
        .map_err(|error| Error::Unexpected(format!("Retirement insight task failed: {error}")))
}

async fn savings_insight<S: GoalServiceTrait + ?Sized>(
    service: &S,
    goal: &Goal,
    valuations: &AccountValuationMap,
    spending: Option<&MonthlySpendingReference>,
    as_of: NaiveDate,
) -> Result<GoalInsight> {
    let overview = service
        .compute_save_up_overview_with_spending(&goal.id, valuations, spending)
        .await?;
    let settings = service
        .get_goal_plan(&goal.id)?
        .map(|plan| plan.settings_json);
    let monthly = settings
        .as_deref()
        .and_then(|settings| plan_number(settings, "monthlyContribution"))
        .filter(|v| *v > 0.0)
        .unwrap_or(0.0);
    let assumed = plan_annual_return(&goal.goal_type, settings.as_deref());
    let settings = settings.unwrap_or_default();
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

/// The insight of a goal whose computation failed: a plan to correct, or a value that
/// cannot be read.
fn failed_insight(goal: &Goal, error: &Error) -> GoalInsight {
    log::warn!(
        "Goal insight unavailable for {} ({})",
        goal.id,
        crate::goals::summary_refresh_error_kind(error)
    );
    let (reason, next_step) = match error {
        // Unreadable or out-of-range plan values: serde and validation errors alike.
        Error::Validation(_) => (GoalStatusReason::PlanToFix, GoalNextStep::FixPlan),
        _ => (
            GoalStatusReason::ValuationUnavailable,
            GoalNextStep::CheckValuations,
        ),
    };
    let mut insight = blank_insight(goal, GoalProgressStatus::Undetermined, reason);
    insight.next_step = next_step;
    insight
}

/// A goal marked achieved: its value is frozen, nothing is computed.
fn achieved_insight(goal: &Goal) -> GoalInsight {
    let mut insight = blank_insight(
        goal,
        GoalProgressStatus::Reached,
        GoalStatusReason::MarkedAchieved,
    );
    insight.required_return = RequiredReturn::of(RequiredReturnKind::AlreadyReached);
    insight
}

/// Every active and achieved goal's insight, in the goal list's order. The Treasury
/// report behind emergency funds is read once for the whole list.
pub async fn compute_goals_insights<S: GoalServiceTrait + ?Sized>(
    service: &S,
    as_of: NaiveDate,
) -> Result<GoalsInsights> {
    let defaults = compute_goal_defaults(service).await;
    compute_insights(service, as_of, true, defaults).await
}

/// The same insights without the retirement goals, which are left out: their status comes
/// from the plan's simulations, too heavy for a read such as the Health Center's alerts.
/// `spending` sizes the emergency funds: the caller reads it once, from a Treasury report
/// it already has, and only when there is an emergency fund; no report is read here.
pub async fn compute_savings_goals_insights<S: GoalServiceTrait + ?Sized>(
    service: &S,
    as_of: NaiveDate,
    spending: Option<MonthlySpendingReference>,
) -> Result<GoalsInsights> {
    let defaults = GoalDefaults {
        monthly_spending: spending,
        annual_returns: DEFAULT_ANNUAL_RETURNS
            .iter()
            .map(|(kind, rate)| (kind.to_string(), *rate))
            .collect(),
    };
    compute_insights(service, as_of, false, defaults).await
}

async fn compute_insights<S: GoalServiceTrait + ?Sized>(
    service: &S,
    as_of: NaiveDate,
    with_retirement: bool,
    defaults: GoalDefaults,
) -> Result<GoalsInsights> {
    let goals: Vec<Goal> = service
        .get_goals()?
        .into_iter()
        .filter(|goal| goal.status_lifecycle != "archived")
        .filter(|goal| with_retirement || goal.goal_type != GOAL_TYPE_RETIREMENT)
        .collect();
    if goals.is_empty() {
        return Ok(GoalsInsights {
            defaults,
            goals: vec![],
        });
    }
    let valuations = if goals.iter().any(|goal| goal.status_lifecycle == "active") {
        Some(service.current_valuation_map().await)
    } else {
        None
    };
    let spending = defaults.monthly_spending.as_ref();
    let mut insights = Vec::with_capacity(goals.len());
    for goal in &goals {
        if goal.status_lifecycle == "achieved" {
            insights.push(achieved_insight(goal));
            continue;
        }
        let computed = match &valuations {
            Some(Ok(valuations)) if goal.goal_type == GOAL_TYPE_RETIREMENT => {
                retirement_insight(service, goal, valuations, as_of).await
            }
            Some(Ok(valuations)) => {
                savings_insight(service, goal, valuations, spending, as_of).await
            }
            _ => Err(Error::Unexpected("Goal valuations are unavailable".into())),
        };
        insights.push(computed.unwrap_or_else(|error| failed_insight(goal, &error)));
    }
    Ok(GoalsInsights {
        defaults,
        goals: insights,
    })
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
            goal_type: "project".into(),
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
        assert_eq!(undated.next_step, GoalNextStep::SetTargetDate);
        assert_eq!(undated.required_monthly_contribution, None);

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
    fn an_undated_goal_is_to_be_specified_with_a_target_date() {
        // Reached in about 1.5 years at this pace: still no pace to judge without a date.
        for monthly in [500.0, 0.0] {
            let undated = insight_for(&goal("active", None), 2_000.0, monthly, true);
            assert_eq!(undated.status, GoalProgressStatus::Undetermined);
            assert_eq!(
                serde_json::to_value(undated.status_reason).unwrap(),
                "no_target_date"
            );
            assert_eq!(undated.next_step, GoalNextStep::SetTargetDate);
        }
        let reached = insight_for(&goal("active", None), 12_000.0, 0.0, true);
        assert_eq!(reached.status, GoalProgressStatus::Reached);
    }

    #[test]
    fn a_target_date_of_today_is_not_past_due() {
        let today = insight_for(&goal("active", Some("2026-01-01")), 2_000.0, 300.0, true);
        assert_eq!(today.status_reason, GoalStatusReason::ProjectedShare);
        assert_eq!(today.next_step, GoalNextStep::RaiseMonthly);
        // No month-end is left: the shortfall as one amount.
        assert_eq!(today.required_monthly_contribution, Some(8_000.0));
    }

    #[test]
    fn default_returns_follow_the_goal_type() {
        assert_eq!(default_annual_return("emergency_fund"), 0.02);
        assert_eq!(default_annual_return("project"), 0.02);
        assert_eq!(default_annual_return("home"), 0.03);
        assert_eq!(default_annual_return("education"), 0.04);
        assert_eq!(default_annual_return("custom_save_up"), 0.05);
        assert_eq!(default_annual_return("unknown"), 0.05);
        assert_eq!(plan_annual_return("project", None), 0.02);
        assert_eq!(
            plan_annual_return("project", Some(r#"{"monthlyContribution":100}"#)),
            0.02
        );
        assert_eq!(
            plan_annual_return("project", Some(r#"{"expectedAnnualReturn":0.035}"#)),
            0.035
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
