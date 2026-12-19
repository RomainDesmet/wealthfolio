import type { GoalProgressStatus, GoalType, RequiredReturnDTO } from "@/lib/types";

/** The Spending tab's average monthly spending, as the Treasury tab computes it. */
export interface MonthlySpendingReference {
  averageMonthlySpending: number;
  /** "YYYY-MM": the first and last complete months of the average. */
  averageFrom: string | null;
  averageTo: string | null;
  currency: string;
}

export type GoalStatusReason =
  | "reached"
  | "marked_achieved"
  | "projected_share"
  | "completion_date"
  | "never_reached"
  | "past_due"
  | "success_probability"
  | "no_target"
  | "no_plan"
  | "valuation_unavailable";

export type GoalNextStep =
  | "mark_achieved"
  | "link_accounts"
  | "set_target_amount"
  | "set_target_date"
  | "past_due"
  | "raise_monthly"
  | "keep_pace"
  | "open_retirement_plan"
  | "check_valuations"
  | "none";

/** Mirrors crates/core/src/goals/goal_insights.rs `GoalInsight`. */
export interface GoalInsight {
  goalId: string;
  goalType: GoalType;
  status: GoalProgressStatus;
  statusReason: GoalStatusReason;
  projectedRatio: number | null;
  successProbability: number | null;
  planningHorizonAge: number | null;
  currentValue: number | null;
  targetAmount: number | null;
  targetDate: string | null;
  projectedCompletionDate: string | null;
  monthlyContribution: number | null;
  assumedAnnualReturn: number | null;
  requiredReturn: RequiredReturnDTO;
  requiredMonthlyContribution: number | null;
  reserveMonths: number | null;
  nextStep: GoalNextStep;
}

export interface GoalsInsights {
  monthlySpending: MonthlySpendingReference | null;
  goals: GoalInsight[];
}
