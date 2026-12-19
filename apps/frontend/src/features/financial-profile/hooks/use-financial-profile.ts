import { useQuery } from "@tanstack/react-query";

import { QueryKeys } from "@/lib/query-keys";

import { getDebtRatio, getFinancialProfile } from "../adapters";
import type { DebtRatio, FinancialProfile } from "../types";

/**
 * The debt ratio, under the alternative holdings' key: adding, editing or repaying a
 * liability refreshes it with the Liabilities tab.
 */
export function useDebtRatio(enabled = true) {
  return useQuery<DebtRatio, Error>({
    queryKey: [QueryKeys.ALTERNATIVE_HOLDINGS, "debtRatio"],
    queryFn: getDebtRatio,
    enabled,
  });
}

/**
 * The Overview's profile, under the allocations' key: every change that refreshes the
 * allocations (holdings, prices, classifications) refreshes it too.
 */
export function useFinancialProfile(enabled = true) {
  return useQuery<FinancialProfile, Error>({
    queryKey: [QueryKeys.PORTFOLIO_ALLOCATIONS, "financialProfile"],
    queryFn: getFinancialProfile,
    enabled,
  });
}
