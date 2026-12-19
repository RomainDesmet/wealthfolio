import { useQuery } from "@tanstack/react-query";

import { QueryKeys } from "@/lib/query-keys";

import { getDebtRatio, getFinancialProfile } from "../adapters";
import type { DebtRatio, FinancialProfile } from "../types";

/**
 * The debt ratio, under its own key: the liability, Spending, treasury-settings and
 * portfolio changes that move it invalidate `FINANCIAL_PROFILE`.
 */
export function useDebtRatio(enabled = true) {
  return useQuery<DebtRatio, Error>({
    queryKey: [QueryKeys.FINANCIAL_PROFILE, "debtRatio"],
    queryFn: getDebtRatio,
    enabled,
  });
}

/**
 * The Overview's profile, under its own key, so that refreshing the allocations alone does
 * not recompute every line: holdings, prices, classifications, liabilities, Spending and
 * the treasury settings invalidate `FINANCIAL_PROFILE`.
 */
export function useFinancialProfile(enabled = true) {
  return useQuery<FinancialProfile, Error>({
    queryKey: [QueryKeys.FINANCIAL_PROFILE, "profile"],
    queryFn: getFinancialProfile,
    enabled,
  });
}
