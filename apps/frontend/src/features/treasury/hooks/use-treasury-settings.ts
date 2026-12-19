import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { QueryKeys } from "@/lib/query-keys";

import { getTreasurySettings, updateTreasurySettings } from "../adapters";
import type { TreasurySettings, TreasurySettingsUpdate } from "../types";

const EMPTY: TreasurySettings = {
  liquidityLevels: {},
  lowBalanceThreshold: null,
  dismissedRecurrences: [],
  debtRatioExcludedIncome: [],
};

export function useTreasurySettings() {
  const query = useQuery<TreasurySettings, Error>({
    queryKey: [QueryKeys.SPENDING_TREASURY_SETTINGS],
    queryFn: getTreasurySettings,
  });
  return { ...query, settings: query.data ?? EMPTY };
}

/** The settings once `patch` is applied, as the server applies it. */
export function applyTreasurySettings(
  settings: TreasurySettings,
  patch: TreasurySettingsUpdate,
): TreasurySettings {
  const levels = { ...settings.liquidityLevels };
  for (const [accountId, level] of Object.entries(patch.liquidityLevels ?? {})) {
    if (level === null) delete levels[accountId];
    else levels[accountId] = level;
  }
  const restored = new Set(patch.restoreRecurrences ?? []);
  const dismissed = [
    ...new Set([...settings.dismissedRecurrences, ...(patch.dismissRecurrences ?? [])]),
  ]
    .filter((id) => !restored.has(id))
    .sort();
  return {
    liquidityLevels: levels,
    lowBalanceThreshold:
      patch.lowBalanceThreshold === undefined
        ? settings.lowBalanceThreshold
        : patch.lowBalanceThreshold,
    dismissedRecurrences: dismissed,
    debtRatioExcludedIncome: patch.debtRatioExcludedIncome
      ? [...new Set(patch.debtRatioExcludedIncome)].sort()
      : settings.debtRatioExcludedIncome,
  };
}

/**
 * Saves a change, shown at once; the report follows, since levels and dismissals shape it.
 * The server applies each change to what it holds, so two quick ones both land.
 */
export function useUpdateTreasurySettings() {
  const queryClient = useQueryClient();
  const key = [QueryKeys.SPENDING_TREASURY_SETTINGS];
  return useMutation<
    TreasurySettings,
    Error,
    TreasurySettingsUpdate,
    { previous: TreasurySettings | undefined }
  >({
    mutationFn: updateTreasurySettings,
    onMutate: async (patch) => {
      await queryClient.cancelQueries({ queryKey: key });
      const previous = queryClient.getQueryData<TreasurySettings>(key);
      queryClient.setQueryData(key, applyTreasurySettings(previous ?? EMPTY, patch));
      return { previous };
    },
    onError: (_error, _patch, context) => {
      queryClient.setQueryData(key, context?.previous);
    },
    onSuccess: (settings) => {
      queryClient.setQueryData(key, settings);
    },
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: [QueryKeys.SPENDING_TREASURY] });
      // The debt ratio counts the income the settings choose; the profile reads the reserve.
      void queryClient.invalidateQueries({ queryKey: [QueryKeys.FINANCIAL_PROFILE] });
      // The low-balance alert reads the levels and the threshold.
      void queryClient.invalidateQueries({ queryKey: [QueryKeys.ALERTS] });
    },
  });
}
