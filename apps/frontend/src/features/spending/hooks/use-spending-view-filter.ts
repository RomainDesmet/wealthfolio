import { useMemo } from "react";
import { useTranslation } from "react-i18next";

import { usePersistentState } from "@/hooks/use-persistent-state";

import {
  isSpendingFilterActive,
  NO_SPENDING_FILTER,
  normalizeSpendingViewFilter,
  sameSpendingFilter,
  SPENDING_VIEW_FILTER_STORAGE_KEY,
  spendingFilterRequest,
  type SpendingViewFilter,
} from "../lib/spending-filter";
import type { SpendingSavedFilter } from "../types";
import { useSpendingFilterOptions } from "./use-spending-filter-options";
import { useSpendingSettings } from "./use-spending-settings";

const NO_SAVED_FILTERS: SpendingSavedFilter[] = [];

/**
 * The account/category filter shared by the spending dashboard tab and the
 * spending insights. Kept per profile like the selected period, so it holds
 * across pages and reloads. Accounts and categories that no longer exist
 * leave it.
 */
export function useSpendingViewFilter() {
  const [stored, setFilter] = usePersistentState<SpendingViewFilter>(
    SPENDING_VIEW_FILTER_STORAGE_KEY,
    NO_SPENDING_FILTER,
  );
  const { sanitize } = useSpendingFilterOptions();
  const filter = useMemo(() => sanitize(normalizeSpendingViewFilter(stored)), [stored, sanitize]);
  const request = useMemo(() => spendingFilterRequest(filter), [filter]);
  return { filter, setFilter, request };
}

/** The saved filters, without accounts and categories that no longer exist. */
export function useSavedSpendingFilters(): SpendingSavedFilter[] {
  const { settings } = useSpendingSettings();
  const { sanitize } = useSpendingFilterOptions();
  const saved = settings?.savedFilters ?? NO_SAVED_FILTERS;
  return useMemo(() => saved.map(sanitize), [saved, sanitize]);
}

/** Name of the active filter: a saved filter it matches, else "Custom filter". */
export function useActiveSpendingFilterLabel(): string | null {
  const { t } = useTranslation();
  const { filter } = useSpendingViewFilter();
  const savedFilters = useSavedSpendingFilters();
  if (!isSpendingFilterActive(filter)) return null;
  const saved = savedFilters.find((f) => sameSpendingFilter(f, filter));
  return saved?.name ?? t("spending:viewFilters.customFilter");
}

/** Caption for an active filter: "Filter: <saved name>", or "Custom filter". */
export function useActiveSpendingFilterCaption(): string | null {
  const { t } = useTranslation();
  const { filter } = useSpendingViewFilter();
  const savedFilters = useSavedSpendingFilters();
  if (!isSpendingFilterActive(filter)) return null;
  const saved = savedFilters.find((f) => sameSpendingFilter(f, filter));
  return saved
    ? t("spending:viewFilters.activeHint", { name: saved.name })
    : t("spending:viewFilters.customFilter");
}
