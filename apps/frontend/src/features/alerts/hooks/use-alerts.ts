import i18n from "i18next";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "@wealthfolio/ui/components/ui/use-toast";

import { useAuth } from "@/context/auth-context";
import { QueryKeys } from "@/lib/query-keys";

import {
  dismissAlert,
  getAlertSettings,
  getAlerts,
  getCachedAlerts,
  restoreAlert,
  updateAlertSettings,
} from "../adapters/alerts";
import type { AlertSettings, AlertsReport } from "../types";

/** The page's alerts; the badge's sit under the same root, so one invalidation reaches both. */
export const ALERTS_QUERY_KEY = [QueryKeys.ALERTS] as const;
export const ALERTS_BADGE_QUERY_KEY = [QueryKeys.ALERTS, "badge"] as const;
export const ALERT_SETTINGS_QUERY_KEY = ["alertSettings"] as const;

/** The server keeps computed alerts this long; asking sooner reuses them anyway. */
const ALERTS_STALE_MS = 5 * 60 * 1000;
/** While the server computes for the badge, it is asked again this often. */
const BADGE_PENDING_POLL_MS = 15 * 1000;

/** The alerts of the moment, for the Santé page: computed when the server has none fresh. */
export function useAlerts() {
  const { isAuthenticated, statusLoading } = useAuth();
  return useQuery<AlertsReport, Error>({
    queryKey: ALERTS_QUERY_KEY,
    queryFn: () => getAlerts(false),
    enabled: !statusLoading && isAuthenticated,
    staleTime: ALERTS_STALE_MS,
  });
}

/** The badge's alerts: what the server computed, never a computation of their own, so a
 * dashboard opening costs nothing. Asked again shortly while the server computes. */
export function useAlertsBadge() {
  const { isAuthenticated, statusLoading } = useAuth();
  return useQuery<AlertsReport, Error>({
    queryKey: ALERTS_BADGE_QUERY_KEY,
    queryFn: getCachedAlerts,
    enabled: !statusLoading && isAuthenticated,
    staleTime: ALERTS_STALE_MS,
    refetchInterval: (query) => (query.state.data?.pending ? BADGE_PENDING_POLL_MS : false),
  });
}

/** Computes the alerts again, as the Santé page's refresh does. */
export function useRefreshAlerts() {
  const queryClient = useQueryClient();
  return useMutation<AlertsReport, Error>({
    mutationFn: () => getAlerts(true),
    onSuccess: (report) => {
      queryClient.setQueryData(ALERTS_QUERY_KEY, report);
      queryClient.setQueryData(ALERTS_BADGE_QUERY_KEY, report);
    },
  });
}

export function useDismissAlert() {
  const queryClient = useQueryClient();
  return useMutation<AlertsReport, Error, string>({
    mutationFn: dismissAlert,
    onSuccess: (report) => {
      queryClient.setQueryData(ALERTS_QUERY_KEY, report);
      queryClient.setQueryData(ALERTS_BADGE_QUERY_KEY, report);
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
      queryClient.setQueryData(ALERTS_BADGE_QUERY_KEY, report);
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
