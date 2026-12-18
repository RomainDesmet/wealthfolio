// Spending settings (toggle + opted-in account list + excluded categories)
export interface SpendingSettings {
  enabled: boolean;
  accountIds: string[];
  excludedCategoryIds: string[];
  /** Named account/category selections; absent from backends that predate them. */
  savedFilters?: SpendingSavedFilter[];
}

export interface SpendingSettingsUpdate {
  enabled?: boolean;
  accountIds?: string[];
  excludedCategoryIds?: string[];
  savedFilters?: SpendingSavedFilter[];
}

/**
 * A saved spending view filter: which accounts and spending categories count,
 * and whether linked refunds are listed. `null` keeps every account (or
 * category), including ones added later.
 */
export interface SpendingSavedFilter {
  id: string;
  name: string;
  accountIds: string[] | null;
  /** Category ids (descendants included); `__uncategorized__` keeps uncategorized spend. */
  categoryIds: string[] | null;
  /** Leave refunds linked to their purchase out of the spending lists. */
  hideLinkedRefunds: boolean;
}

// SpendingSummary — multi-period rollup consumed by the spending overview UI
export type SpendingPeriod = "TOTAL" | "YTD" | "LAST_YEAR" | "TWO_YEARS_AGO";

export interface CategorySpending {
  categoryId: string | null;
  categoryName: string;
  color: string | null;
  amount: number;
  transactionCount: number;
}

export interface SubcategorySpending {
  subcategoryId: string | null;
  subcategoryName: string;
  categoryId: string | null;
  categoryName: string;
  color: string | null;
  amount: number;
  transactionCount: number;
}

export interface SpendingSummary {
  period: string;
  byMonth: Record<string, number>;
  byCategory: Record<string, CategorySpending>;
  bySubcategory: Record<string, SubcategorySpending>;
  byAccount: Record<string, number>;
  byMonthByCategory: Record<string, Record<string, number>>;
  byMonthBySubcategory: Record<string, Record<string, number>>;
  totalSpending: number;
  currency: string;
  monthlyAverage: number;
  transactionCount: number;
  yoyGrowth: number | null;
}
