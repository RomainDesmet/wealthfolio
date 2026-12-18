import { useMemo } from "react";

import { usePersistentState } from "@/hooks/use-persistent-state";

import {
  NO_SPENDING_FILTER,
  normalizeSpendingViewFilter,
  SPENDING_VIEW_FILTER_STORAGE_KEY,
  spendingFilterRequest,
  type SpendingViewFilter,
} from "../lib/spending-filter";

/**
 * The account/category filter shared by the spending dashboard tab and the
 * spending insights. Kept per profile like the selected period, so it holds
 * across pages and reloads.
 */
export function useSpendingViewFilter() {
  const [stored, setFilter] = usePersistentState<SpendingViewFilter>(
    SPENDING_VIEW_FILTER_STORAGE_KEY,
    NO_SPENDING_FILTER,
  );
  const filter = useMemo(() => normalizeSpendingViewFilter(stored), [stored]);
  const request = useMemo(() => spendingFilterRequest(filter), [filter]);
  return { filter, setFilter, request };
}
