import i18n from "i18next";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "@wealthfolio/ui/components/ui/use-toast";

import { useAuth } from "@/context/auth-context";

import {
  dismissAlert,
  getAlertSettings,
  getAlerts,
  restoreAlert,
  updateAlertSettings,
} from "../adapters/alerts";
import type { AlertSettings, AlertsReport } from "../types";

export const ALERTS_QUERY_KEY = ["alerts"] as const;
export const ALERT_SETTINGS_QUERY_KEY = ["alertSettings"] as const;

/** The server keeps computed alerts this long; asking sooner reuses them anyway. */
const ALERTS_STALE_MS = 5 * 60 * 1000;

/** The alerts of the moment, for the Santé page and its badge. */
export function useAlerts() {
  const { isAuthenticated, statusLoading } = useAuth();
  return useQuery<AlertsReport, Error>({
    queryKey: ALERTS_QUERY_KEY,
    queryFn: () => getAlerts(false),
    enabled: !statusLoading && isAuthenticated,
    staleTime: ALERTS_STALE_MS,
  });
}

/** Computes the alerts again, as the Santé page's refresh does. */
export function useRefreshAlerts() {
  const queryClient = useQueryClient();
  return useMutation<AlertsReport, Error>({
    mutationFn: () => getAlerts(true),
    onSuccess: (report) => queryClient.setQueryData(ALERTS_QUERY_KEY, report),
  });
}

export function useDismissAlert() {
  const queryClient = useQueryClient();
  return useMutation<AlertsReport, Error, string>({
    mutationFn: dismissAlert,
    onSuccess: (report) => {
      queryClient.setQueryData(ALERTS_QUERY_KEY, report);
      toast.success(i18n.t("alerts:toast.dismissed"));
    },
    onError: (error) =>
      toast.error(i18n.t("alerts:toast.dismiss_failed"), { description: error.message }),
  });
}

export function useRestoreAlert() {
  const queryClient = useQueryClient();
  return useMutation<AlertsReport, Error, string>({
    mutationFn: restoreAlert,
    onSuccess: (report) => {
      queryClient.setQueryData(ALERTS_QUERY_KEY, report);
      toast.success(i18n.t("alerts:toast.restored"));
    },
    onError: (error) =>
      toast.error(i18n.t("alerts:toast.restore_failed"), { description: error.message }),
  });
}

export function useAlertSettings() {
  return useQuery<AlertSettings, Error>({
    queryKey: ALERT_SETTINGS_QUERY_KEY,
    queryFn: getAlertSettings,
  });
}

/** Saves the settings; the alerts are computed again with them. */
export function useUpdateAlertSettings() {
  const queryClient = useQueryClient();
  return useMutation<AlertSettings, Error, AlertSettings>({
    mutationFn: updateAlertSettings,
    onSuccess: (settings) => {
      queryClient.setQueryData(ALERT_SETTINGS_QUERY_KEY, settings);
      void queryClient.invalidateQueries({ queryKey: ALERTS_QUERY_KEY });
      toast.success(i18n.t("alerts:toast.settings_saved"));
    },
    onError: (error) =>
      toast.error(i18n.t("alerts:toast.settings_failed"), { description: error.message }),
  });
}
