import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { getLookThroughExposure } from "@/adapters";
import { QueryKeys } from "@/lib/query-keys";
import type { AccountScope, LookThroughExposure } from "@/lib/types";

/**
 * Country and sector exposure of the scope, looking inside funds. The key sits under the
 * allocations key, so every change that refreshes the allocations (classifications, holdings,
 * prices) refreshes this one too.
 */
export function useLookThroughExposure(
  accountFilter: AccountScope,
  options: { enabled?: boolean } = {},
) {
  const isEnabled =
    (options.enabled ?? true) &&
    (accountFilter.type !== "account" || accountFilter.accountId.trim().length > 0);

  const { data, isLoading, isError } = useQuery<LookThroughExposure, Error>({
    queryKey: [QueryKeys.PORTFOLIO_ALLOCATIONS, "lookThroughExposure", accountFilter],
    queryFn: () => getLookThroughExposure(accountFilter),
    enabled: isEnabled,
    placeholderData: keepPreviousData,
  });

  return { exposure: data, isLoading, isError };
}
