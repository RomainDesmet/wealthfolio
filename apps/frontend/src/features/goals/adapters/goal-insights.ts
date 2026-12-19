import { invoke, logger } from "#platform";

import type { GoalDefaults, GoalsInsights } from "../insights/types";

/** Status, required return and next step of every active and achieved goal. */
export const getGoalsInsights = async (): Promise<GoalsInsights> => {
  try {
    return await invoke<GoalsInsights>("get_goals_insights");
  } catch (error) {
    logger.error("Error fetching goal insights.");
    throw error;
  }
};

/** The average monthly spending and each savings type's default return; computes no goal. */
export const getGoalDefaults = async (): Promise<GoalDefaults> => {
  try {
    return await invoke<GoalDefaults>("get_goal_defaults");
  } catch (error) {
    logger.error("Error fetching goal defaults.");
    throw error;
  }
};
