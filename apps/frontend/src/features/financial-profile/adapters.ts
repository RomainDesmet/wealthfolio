import { invoke, logger } from "#platform";

import type { DebtRatio, FinancialProfile } from "./types";

export const getDebtRatio = async (): Promise<DebtRatio> => {
  try {
    return await invoke<DebtRatio>("get_debt_ratio");
  } catch (e) {
    logger.error("Error fetching the debt ratio.");
    throw e;
  }
};

export const getFinancialProfile = async (): Promise<FinancialProfile> => {
  try {
    return await invoke<FinancialProfile>("get_financial_profile");
  } catch (e) {
    logger.error("Error fetching the financial profile.");
    throw e;
  }
};
