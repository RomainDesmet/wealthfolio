import { useMemo } from "react";
import { useTranslation } from "react-i18next";

import { useAccounts } from "@/hooks/use-accounts";
import { useNameComparator } from "@/hooks/use-name-comparator";
import { useTaxonomy } from "@/hooks/use-taxonomies";
import { getCategoryLabel } from "@/lib/taxonomy-labels";

import { UNCATEGORIZED_CATEGORY_ID } from "../lib/insight-projection";
import {
  buildCategoryTree,
  expandCategorySelection,
  sanitizeSpendingFilter,
  type SpendingViewFilter,
} from "../lib/spending-filter";
import { useSpendingSettings } from "./use-spending-settings";

const SPENDING_TAXONOMY = "spending_categories";

export interface SpendingFilterAccountOption {
  id: string;
  name: string;
  currency: string;
  accountType: string;
}

export interface SpendingFilterCategoryOption {
  id: string;
  name: string;
  color: string | null;
}

/**
 * What a spending filter can select: the tracked spending accounts and the
 * spending categories the settings do not already exclude, plus uncategorized.
 */
export function useSpendingFilterOptions() {
  const { t } = useTranslation();
  const compareNames = useNameComparator();
  const {
    accountIds: trackedIds,
    excludedCategoryIds,
    isLoading: settingsLoading,
  } = useSpendingSettings();
  const { accounts, isLoading: accountsLoading } = useAccounts({ filterActive: false });
  const taxonomy = useTaxonomy(SPENDING_TAXONOMY);

  const accountOptions = useMemo<SpendingFilterAccountOption[]>(() => {
    const tracked = new Set(trackedIds ?? []);
    return accounts
      .filter((account) => tracked.has(account.id))
      .sort((a, b) => compareNames(a.name, b.name))
      .map(({ id, name, currency, accountType }) => ({ id, name, currency, accountType }));
  }, [accounts, trackedIds, compareNames]);

  const { categoryOptions, tree } = useMemo(() => {
    const all = taxonomy.data?.categories ?? [];
    const excluded = expandCategorySelection(excludedCategoryIds ?? [], buildCategoryTree(all));
    const visible = all
      .filter((category) => !excluded.has(category.id))
      .sort((a, b) => a.sortOrder - b.sortOrder);
    const options = new Map<string, SpendingFilterCategoryOption>(
      visible.map((category) => [
        category.id,
        {
          id: category.id,
          name: getCategoryLabel(t, category.taxonomyId, category.id, category.name),
          color: category.color ?? null,
        },
      ]),
    );
    options.set(UNCATEGORIZED_CATEGORY_ID, {
      id: UNCATEGORIZED_CATEGORY_ID,
      name: t("spending:insightsPage.uncategorized"),
      color: null,
    });
    return { categoryOptions: options, tree: buildCategoryTree(visible) };
  }, [taxonomy.data?.categories, excludedCategoryIds, t]);

  const isLoading = settingsLoading || accountsLoading || taxonomy.isLoading;
  // Ids of deleted accounts and merged or deleted categories leave a filter;
  // only once everything loaded, so nothing is dropped while it arrives.
  const sanitize = useMemo(() => {
    if (isLoading) return <T extends SpendingViewFilter>(filter: T) => filter;
    const known = new Set(accountOptions.map((account) => account.id));
    return <T extends SpendingViewFilter>(filter: T): T => {
      const clean = sanitizeSpendingFilter(filter, known, tree);
      return clean === filter ? filter : { ...filter, ...clean };
    };
  }, [isLoading, accountOptions, tree]);

  return {
    accounts: accountOptions,
    categories: categoryOptions,
    tree,
    isLoading,
    sanitize,
  };
}
