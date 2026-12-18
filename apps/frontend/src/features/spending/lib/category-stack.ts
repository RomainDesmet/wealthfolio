import { UNCATEGORIZED_CATEGORY_ID } from "./insight-projection";

/** Series that gathers the top-level categories past the largest ones. */
export const OTHER_CATEGORY_SERIES_ID = "__other__";

/** Most stacked series in the spending chart, "Other" included. */
export const MAX_CATEGORY_SERIES = 8;

/** Theme colours for categories saved without one. */
const FALLBACK_COLORS = [
  "var(--chart-1)",
  "var(--chart-2)",
  "var(--chart-3)",
  "var(--chart-4)",
  "var(--chart-5)",
  "var(--chart-6)",
  "var(--chart-7)",
  "var(--chart-8)",
  "var(--chart-9)",
];

export interface CategoryMeta {
  name: string;
  color: string | null;
  parentId: string | null;
}

export interface CategorySeries {
  /** Top-level category id, `UNCATEGORIZED_CATEGORY_ID` or `OTHER_CATEGORY_SERIES_ID`. */
  id: string;
  /** Chart data key: stable for the render, free of characters a path would read. */
  dataKey: string;
  label: string;
  color: string;
  total: number;
  /**
   * The top-level categories a click on this series lists: itself, or every
   * category gathered in "Other". Empty for the uncategorized series, which
   * has no category to filter on.
   */
  categoryIds: string[];
}

interface DayCategoryAmount {
  date: string;
  categoryId: string;
  amount: number;
}

/** The top-level ancestor of a category (itself when it has no parent). */
export function topLevelCategoryId(categoryId: string, meta: Map<string, CategoryMeta>): string {
  const seen = new Set<string>([categoryId]);
  let current = categoryId;
  let parentId = meta.get(current)?.parentId ?? null;
  while (parentId && !seen.has(parentId) && meta.has(parentId)) {
    seen.add(parentId);
    current = parentId;
    parentId = meta.get(current)?.parentId ?? null;
  }
  return current;
}

/**
 * One series per top-level category with a positive total, largest first.
 * The rest share a final "Other" series: past `maxSeries`, and whenever a
 * category nets to zero or below (refunds) but still moves money on some day,
 * so every non-zero amount lands in a series and each bar adds up.
 */
export function buildCategorySeries(
  rows: DayCategoryAmount[],
  meta: Map<string, CategoryMeta>,
  labels: { uncategorized: string; other: string; uncategorizedColor: string; otherColor: string },
  maxSeries = MAX_CATEGORY_SERIES,
): CategorySeries[] {
  const totals = new Map<string, number>();
  const moving = new Set<string>();
  for (const row of rows) {
    const top = topLevelCategoryId(row.categoryId, meta);
    totals.set(top, (totals.get(top) ?? 0) + row.amount);
    if (row.amount !== 0) moving.add(top);
  }
  const ranked = [...totals.entries()]
    .filter(([, total]) => total > 0)
    .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
  const rankedIds = new Set(ranked.map(([id]) => id));
  const leftOver = [...moving].some((id) => !rankedIds.has(id));
  const needsOther = leftOver || ranked.length > maxSeries;
  const kept = needsOther ? ranked.slice(0, maxSeries - 1) : ranked;
  const keptIds = new Set(kept.map(([id]) => id));

  let fallback = 0;
  const series: CategorySeries[] = kept.map(([id, total], index) => {
    const category = meta.get(id);
    const color =
      id === UNCATEGORIZED_CATEGORY_ID
        ? labels.uncategorizedColor
        : (category?.color ?? FALLBACK_COLORS[fallback++ % FALLBACK_COLORS.length]);
    return {
      id,
      dataKey: `category${index}`,
      label: id === UNCATEGORIZED_CATEGORY_ID ? labels.uncategorized : (category?.name ?? id),
      color,
      total,
      categoryIds: id === UNCATEGORIZED_CATEGORY_ID ? [] : [id],
    };
  });
  if (needsOther) {
    let otherTotal = 0;
    const otherIds: string[] = [];
    for (const [id, total] of totals) {
      if (keptIds.has(id)) continue;
      otherTotal += total;
      if (id !== UNCATEGORIZED_CATEGORY_ID) otherIds.push(id);
    }
    series.push({
      id: OTHER_CATEGORY_SERIES_ID,
      dataKey: `category${series.length}`,
      label: labels.other,
      color: labels.otherColor,
      total: otherTotal,
      categoryIds: otherIds.sort(),
    });
  }
  return series;
}

export interface StackSlice {
  series: CategorySeries;
  amount: number;
}

/**
 * The non-zero slices of one stacked bar, spending first (largest first) then
 * refunds, with their sum: the bar's net, as the stacked chart draws it with
 * spending above the axis and refunds below.
 */
export function barSlices(
  row: Record<string, unknown>,
  series: CategorySeries[],
): { slices: StackSlice[]; total: number } {
  const slices = series
    .map((s) => ({ series: s, amount: Number(row[s.dataKey] ?? 0) }))
    .filter(({ amount }) => Number.isFinite(amount) && amount !== 0)
    .sort((a, b) => {
      if (a.amount > 0 !== b.amount > 0) return a.amount > 0 ? -1 : 1;
      return Math.abs(b.amount) - Math.abs(a.amount);
    });
  return { slices, total: slices.reduce((sum, { amount }) => sum + amount, 0) };
}

/**
 * Sums each bucket's category amounts into the series data keys. Categories
 * without a series of their own go to "Other", which `buildCategorySeries`
 * adds whenever such a category moves money.
 */
export function stackCategoryAmounts(
  rows: DayCategoryAmount[],
  meta: Map<string, CategoryMeta>,
  series: CategorySeries[],
  bucketOf: (date: string) => string,
): Map<string, Record<string, number>> {
  const keyByTop = new Map(series.map((s) => [s.id, s.dataKey]));
  const otherKey = keyByTop.get(OTHER_CATEGORY_SERIES_ID);
  const buckets = new Map<string, Record<string, number>>();
  for (const row of rows) {
    const dataKey = keyByTop.get(topLevelCategoryId(row.categoryId, meta)) ?? otherKey;
    if (!dataKey) continue;
    const bucket = bucketOf(row.date);
    const values = buckets.get(bucket) ?? {};
    values[dataKey] = (values[dataKey] ?? 0) + row.amount;
    buckets.set(bucket, values);
  }
  return buckets;
}
