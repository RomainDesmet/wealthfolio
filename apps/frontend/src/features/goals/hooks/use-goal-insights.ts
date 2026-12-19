import { QueryKeys } from "@/lib/query-keys";
import { useQuery } from "@tanstack/react-query";
import { getGoalsInsights } from "../adapters/goal-insights";
import type { GoalInsight, GoalsInsights } from "../insights/types";

/** Under the goal list's key: whatever refreshes the goals refreshes their insights. */
export const GOALS_INSIGHTS_QUERY_KEY = [QueryKeys.GOALS, "insights"] as const;

export function useGoalsInsights() {
  return useQuery<GoalsInsights, Error>({
    queryKey: GOALS_INSIGHTS_QUERY_KEY,
    queryFn: getGoalsInsights,
  });
}

export function insightsByGoal(insights: GoalsInsights | undefined): Map<string, GoalInsight> {
  return new Map((insights?.goals ?? []).map((insight) => [insight.goalId, insight]));
}
