//! Where a goal stands, and the annual return it needs.
//!
//! Four statuses, read from the same projection the goal's chart draws:
//!
//! - `reached`: the funded value already covers the target;
//! - `ahead`: the projection at the target date clears the target by at least
//!   [`AHEAD_PROJECTED_RATIO`] (or, for retirement, the plan succeeds in at least
//!   [`AHEAD_SUCCESS_PROBABILITY`] of the simulated markets);
//! - `on_track`: the projection reaches the target by the date (retirement: at least
//!   [`ON_TRACK_SUCCESS_PROBABILITY`] of the simulations succeed);
//! - `compromised`: the projection falls short, or the date has passed.
//!
//! `undetermined` (« À préciser ») covers what cannot be judged: no target amount, no target
//! date, no plan, a plan to correct, or a funding account whose value is unavailable.
//!
//! The required return is the effective annual rate at which the planned contributions
//! and the current value reach the target on the target date, found by bisection on the
//! projection itself, so it agrees with the chart to the cent.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// The projection clears the target by this much at the target date: « En avance ».
pub const AHEAD_PROJECTED_RATIO: f64 = 1.10;
/// Retirement: share of simulated markets in which the plan succeeds, for « En avance ».
pub const AHEAD_SUCCESS_PROBABILITY: f64 = 0.90;
/// Retirement: share of simulated markets in which the plan succeeds, for « En bonne voie ».
pub const ON_TRACK_SUCCESS_PROBABILITY: f64 = 0.70;
/// Above this annual return a target is out of reach without more contributions: long-run
/// diversified equity returns sit well below it.
pub const REALISTIC_MAX_ANNUAL_RETURN: f64 = 0.12;
/// The solver's range, the save-up and retirement validators' own bounds.
pub const SOLVER_MIN_ANNUAL_RETURN: f64 = -0.20;
pub const SOLVER_MAX_ANNUAL_RETURN: f64 = 0.50;
/// Bisection stops once the bracket is narrower than this (0.0001 %).
const SOLVER_TOLERANCE: f64 = 1e-6;
const SOLVER_MAX_ITERATIONS: u32 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalProgressStatus {
    Reached,
    Ahead,
    OnTrack,
    Compromised,
    Undetermined,
}

impl GoalProgressStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Reached => "reached",
            Self::Ahead => "ahead",
            Self::OnTrack => "on_track",
            Self::Compromised => "compromised",
            Self::Undetermined => "undetermined",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RequiredReturnKind {
    /// The funded value already covers the target.
    AlreadyReached,
    /// `annual_rate` is needed, at most [`REALISTIC_MAX_ANNUAL_RETURN`].
    Rate,
    /// The contributions reach the target without any return; `annual_rate` is the
    /// (negative) return they could still absorb, `None` below the solver's range.
    ContributionsSuffice,
    /// No realistic return reaches the target with the planned contributions;
    /// `annual_rate` is the return that would, when one exists in the solver's range.
    Impossible,
    /// The target date has passed.
    PastDate,
    /// The current value is negative: the balance then shrinks faster as the return rises,
    /// so no single return answers the question.
    NegativeValue,
    /// Without a target date there is no deadline to solve for.
    NoTargetDate,
    /// No target amount.
    NotApplicable,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequiredReturn {
    pub kind: RequiredReturnKind,
    pub annual_rate: Option<f64>,
}

impl RequiredReturn {
    pub fn of(kind: RequiredReturnKind) -> Self {
        Self {
            kind,
            annual_rate: None,
        }
    }
}

/// The smallest rate in `[lo, hi]` at which `reaches(rate)` holds, for a `reaches` that
/// holds at `hi`, not at `lo`, and only grows with the rate.
pub fn bisect_rate(mut lo: f64, mut hi: f64, reaches: impl Fn(f64) -> bool) -> f64 {
    for _ in 0..SOLVER_MAX_ITERATIONS {
        if hi - lo <= SOLVER_TOLERANCE {
            break;
        }
        let mid = (lo + hi) / 2.0;
        if reaches(mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    hi
}

/// The annual return needed for `reaches` to hold, given that it grows with the rate.
/// `reaches(rate)` tells whether the projection at that rate reaches the target on time.
/// The caller handles a reached target, a missing or past date and a zero target first.
pub fn solve_required_return(reaches: impl Fn(f64) -> bool) -> RequiredReturn {
    if reaches(0.0) {
        let annual_rate = (!reaches(SOLVER_MIN_ANNUAL_RETURN))
            .then(|| bisect_rate(SOLVER_MIN_ANNUAL_RETURN, 0.0, &reaches));
        return RequiredReturn {
            kind: RequiredReturnKind::ContributionsSuffice,
            annual_rate,
        };
    }
    if reaches(REALISTIC_MAX_ANNUAL_RETURN) {
        return RequiredReturn {
            kind: RequiredReturnKind::Rate,
            annual_rate: Some(bisect_rate(0.0, REALISTIC_MAX_ANNUAL_RETURN, &reaches)),
        };
    }
    let annual_rate = reaches(SOLVER_MAX_ANNUAL_RETURN).then(|| {
        bisect_rate(
            REALISTIC_MAX_ANNUAL_RETURN,
            SOLVER_MAX_ANNUAL_RETURN,
            &reaches,
        )
    });
    RequiredReturn {
        kind: RequiredReturnKind::Impossible,
        annual_rate,
    }
}

/// A savings goal's status from its projection.
///
/// `projected_at_target` is the projected value on the target date. Returns the status
/// and, for a dated goal, the projected share of the target reached on the date (the
/// current share once the date has passed). Without a target date there is no pace to
/// judge: the goal is `undetermined` until it is reached. A target date of today has not
/// passed yet, as for the savings contributions the retirement plan counts.
pub fn save_up_progress_status(
    current_value: f64,
    target_amount: f64,
    target_date: Option<NaiveDate>,
    as_of: NaiveDate,
    projected_at_target: f64,
) -> (GoalProgressStatus, Option<f64>) {
    if target_amount.is_nan() || target_amount <= 0.0 {
        return (GoalProgressStatus::Undetermined, None);
    }
    if current_value >= target_amount {
        return (
            GoalProgressStatus::Reached,
            Some(current_value / target_amount),
        );
    }
    let Some(target_date) = target_date else {
        return (GoalProgressStatus::Undetermined, None);
    };
    if target_date < as_of {
        return (
            GoalProgressStatus::Compromised,
            Some(current_value / target_amount),
        );
    }
    let ratio = projected_at_target / target_amount;
    let status = if ratio >= AHEAD_PROJECTED_RATIO {
        GoalProgressStatus::Ahead
    } else if ratio >= 1.0 {
        GoalProgressStatus::OnTrack
    } else {
        GoalProgressStatus::Compromised
    };
    (status, Some(ratio))
}

/// A retirement plan's status from the deterministic overview and the simulations.
pub fn retirement_progress_status(achieved: bool, success_probability: f64) -> GoalProgressStatus {
    if achieved {
        GoalProgressStatus::Reached
    } else if success_probability >= AHEAD_SUCCESS_PROBABILITY {
        GoalProgressStatus::Ahead
    } else if success_probability >= ON_TRACK_SUCCESS_PROBABILITY {
        GoalProgressStatus::OnTrack
    } else {
        GoalProgressStatus::Compromised
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AS_OF: NaiveDate = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    /// One lump sum growing for `years` at the rate.
    fn lump_sum(current: f64, target: f64, years: f64) -> impl Fn(f64) -> bool {
        move |rate: f64| current * (1.0 + rate).powf(years) >= target
    }

    #[test]
    fn lump_sum_needs_the_closed_form_rate() {
        let required = solve_required_return(lump_sum(10_000.0, 12_000.0, 4.0));
        assert_eq!(required.kind, RequiredReturnKind::Rate);
        let expected = (1.2f64).powf(0.25) - 1.0;
        assert!((required.annual_rate.unwrap() - expected).abs() < 1e-5);
    }

    #[test]
    fn contributions_alone_mean_a_negative_required_return() {
        // 10 000 now must be 9 000 in two years: it can lose about 5.1 % a year.
        let required = solve_required_return(lump_sum(10_000.0, 9_000.0, 2.0));
        assert_eq!(required.kind, RequiredReturnKind::ContributionsSuffice);
        let rate = required.annual_rate.unwrap();
        assert!(rate < 0.0);
        assert!((rate - ((0.9f64).sqrt() - 1.0)).abs() < 1e-5);

        // Reached even at the solver's floor: no rate to report.
        let floor = solve_required_return(lump_sum(10_000.0, 1_000.0, 2.0));
        assert_eq!(floor.kind, RequiredReturnKind::ContributionsSuffice);
        assert_eq!(floor.annual_rate, None);
    }

    #[test]
    fn unrealistic_returns_are_impossible_without_more_contributions() {
        // Doubling in two years takes about 41 % a year.
        let required = solve_required_return(lump_sum(10_000.0, 20_000.0, 2.0));
        assert_eq!(required.kind, RequiredReturnKind::Impossible);
        assert!((required.annual_rate.unwrap() - (2f64.sqrt() - 1.0)).abs() < 1e-5);

        // Nothing saved and nothing planned: no return at all reaches it.
        let never = solve_required_return(lump_sum(0.0, 1_000.0, 5.0));
        assert_eq!(never.kind, RequiredReturnKind::Impossible);
        assert_eq!(never.annual_rate, None);
    }

    #[test]
    fn statuses_follow_the_projected_share_of_the_target() {
        let td = Some(date(2028, 1, 1));
        let status = |projected: f64| save_up_progress_status(500.0, 1_000.0, td, AS_OF, projected);
        assert_eq!(status(1_200.0), (GoalProgressStatus::Ahead, Some(1.2)));
        assert_eq!(status(1_100.0).0, GoalProgressStatus::Ahead);
        assert_eq!(status(1_099.0).0, GoalProgressStatus::OnTrack);
        assert_eq!(status(1_000.0).0, GoalProgressStatus::OnTrack);
        assert_eq!(status(920.0), (GoalProgressStatus::Compromised, Some(0.92)));
    }

    #[test]
    fn reached_past_due_undated_and_untargeted_goals() {
        let td = Some(date(2028, 1, 1));
        assert_eq!(
            save_up_progress_status(1_000.0, 1_000.0, td, AS_OF, 0.0).0,
            GoalProgressStatus::Reached
        );
        assert_eq!(
            save_up_progress_status(400.0, 1_000.0, Some(date(2025, 6, 1)), AS_OF, 400.0),
            (GoalProgressStatus::Compromised, Some(0.4))
        );
        // The target date is today and the money is not there: judged on the day's
        // projection, not as a passed date.
        assert_eq!(
            save_up_progress_status(400.0, 1_000.0, Some(AS_OF), AS_OF, 400.0),
            (GoalProgressStatus::Compromised, Some(0.4))
        );
        assert_eq!(
            save_up_progress_status(400.0, 1_000.0, Some(AS_OF), AS_OF, 1_000.0),
            (GoalProgressStatus::OnTrack, Some(1.0))
        );
        assert_eq!(
            save_up_progress_status(400.0, 0.0, td, AS_OF, 0.0).0,
            GoalProgressStatus::Undetermined
        );
    }

    #[test]
    fn an_undated_goal_is_to_be_specified_until_reached() {
        assert_eq!(
            save_up_progress_status(400.0, 1_000.0, None, AS_OF, 0.0),
            (GoalProgressStatus::Undetermined, None)
        );
        assert_eq!(
            save_up_progress_status(1_000.0, 1_000.0, None, AS_OF, 0.0),
            (GoalProgressStatus::Reached, Some(1.0))
        );
    }

    #[test]
    fn retirement_status_thresholds() {
        assert_eq!(
            retirement_progress_status(true, 0.1),
            GoalProgressStatus::Reached
        );
        assert_eq!(
            retirement_progress_status(false, 0.95),
            GoalProgressStatus::Ahead
        );
        assert_eq!(
            retirement_progress_status(false, 0.90),
            GoalProgressStatus::Ahead
        );
        assert_eq!(
            retirement_progress_status(false, 0.89),
            GoalProgressStatus::OnTrack
        );
        assert_eq!(
            retirement_progress_status(false, 0.70),
            GoalProgressStatus::OnTrack
        );
        assert_eq!(
            retirement_progress_status(false, 0.69),
            GoalProgressStatus::Compromised
        );
    }
}
