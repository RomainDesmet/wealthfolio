import { invoke, logger } from "#platform";

import type {
  TreasuryReport,
  TreasuryRequest,
  TreasurySettings,
  TreasurySettingsUpdate,
} from "./types";

export const getTreasuryReport = async (request: TreasuryRequest): Promise<TreasuryReport> => {
  try {
    return await invoke<TreasuryReport>("get_treasury_report", { request });
  } catch (e) {
    logger.error("Error fetching treasury report.");
    throw e;
  }
};

export const getTreasurySettings = async (): Promise<TreasurySettings> => {
  try {
    return await invoke<TreasurySettings>("get_treasury_settings");
  } catch (e) {
    logger.error("Error fetching treasury settings.");
    throw e;
  }
};

export const updateTreasurySettings = async (
  update: TreasurySettingsUpdate,
): Promise<TreasurySettings> => {
  try {
    return await invoke<TreasurySettings>("update_treasury_settings", { update });
  } catch (e) {
    logger.error("Error updating treasury settings.");
    throw e;
  }
};
