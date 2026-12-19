import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { QueryKeys } from "@/lib/query-keys";

import { getTreasurySettings, updateTreasurySettings } from "../adapters";
import type { TreasurySettings, TreasurySettingsUpdate } from "../types";

const EMPTY: TreasurySettings = {
  liquidityLevels: {},
  lowBalanceThreshold: null,
  dismissedRecurrences: [],
};

export function useTreasurySettings() {
  const query = useQuery<TreasurySettings, Error>({
    queryKey: [QueryKeys.SPENDING_TREASURY_SETTINGS],
    queryFn: getTreasurySettings,
  });
  return { ...query, settings: query.data ?? EMPTY };
}

/** Saves a change; the report follows, since levels and dismissals shape it. */
export function useUpdateTreasurySettings() {
  const queryClient = useQueryClient();
  return useMutation<TreasurySettings, Error, TreasurySettingsUpdate>({
    mutationFn: updateTreasurySettings,
    onSuccess: (settings) => {
      queryClient.setQueryData([QueryKeys.SPENDING_TREASURY_SETTINGS], settings);
      void queryClient.invalidateQueries({ queryKey: [QueryKeys.SPENDING_TREASURY] });
    },
  });
}
