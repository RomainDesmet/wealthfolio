import { invoke, logger } from "#platform";

import type { AlertSettings, AlertsReport } from "../types";

/** The alerts of the moment; `refresh` computes them again instead of reusing recent ones. */
export const getAlerts = async (refresh = false): Promise<AlertsReport> => {
  try {
    return await invoke<AlertsReport>("get_alerts", { refresh });
  } catch (error) {
    logger.error("Error fetching alerts.");
    throw error;
  }
};

/** The badge's read: only what was computed, never a computation. With nothing computed
 * yet the report is `pending` and a computation starts in the background. */
export const getCachedAlerts = async (): Promise<AlertsReport> => {
  try {
    return await invoke<AlertsReport>("get_alerts", { cached: true });
  } catch (error) {
    logger.error("Error fetching alerts.");
    throw error;
  }
};

/** Hides an alert until its figure gets materially worse; returns the alerts after it. */
export const dismissAlert = async (alertId: string): Promise<AlertsReport> =>
  invoke<AlertsReport>("dismiss_alert", { alertId });

/** Shows a dismissed alert again; returns the alerts after it. */
export const restoreAlert = async (alertId: string): Promise<AlertsReport> =>
  invoke<AlertsReport>("restore_alert", { alertId });

export const getAlertSettings = async (): Promise<AlertSettings> =>
  invoke<AlertSettings>("get_alert_settings");

export const updateAlertSettings = async (settings: AlertSettings): Promise<AlertSettings> =>
  invoke<AlertSettings>("update_alert_settings", { settings });
