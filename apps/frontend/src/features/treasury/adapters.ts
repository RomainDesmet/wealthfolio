import { invoke, logger } from "#platform";

import type { TreasuryReport, TreasuryRequest } from "./types";

export const getTreasuryReport = async (request: TreasuryRequest): Promise<TreasuryReport> => {
  try {
    return await invoke<TreasuryReport>("get_treasury_report", { request });
  } catch (e) {
    logger.error("Error fetching treasury report.");
    throw e;
  }
};
