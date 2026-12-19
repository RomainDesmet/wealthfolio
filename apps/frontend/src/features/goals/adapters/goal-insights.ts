import { invoke, logger } from "#platform";

import type { GoalsInsights } from "../insights/types";

/** Status, required return and next step of every active and achieved goal. */
export const getGoalsInsights = async (): Promise<GoalsInsights> => {
  try {
    return await invoke<GoalsInsights>("get_goals_insights");
  } catch (error) {
    logger.error("Error fetching goal insights.");
    throw error;
  }
};
