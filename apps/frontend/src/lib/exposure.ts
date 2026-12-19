/**
 * Look-through exposure helpers shared by the overview lenses, the concentration card and the
 * fund composition settings: concentration measures (computed here, nothing leaves the app) and
 * the freshness of a fund composition.
 */
import { isAlternativeAssetKind } from "@/lib/constants";
import type {
  ExposureBreakdown,
  ExposureCategory,
  ExposureContributor,
  Holding,
} from "@/lib/types";

/** Row of a look-through view that is not a country or sector. */
export const UNCOVERED_CATEGORY_ID = "__UNKNOWN__";
export const CRYPTO_CATEGORY_ID = "__CRYPTO__";

/** A fund composition older than this is worth refreshing (compositions drift slowly). */
export const STALE_AFTER_DAYS = 183;

/** Source written by the composition import. */
export const IMPORT_SOURCE = "import";

export function isSyntheticCategory(categoryId: string): boolean {
  return categoryId === UNCOVERED_CATEGORY_ID || categoryId === CRYPTO_CATEGORY_ID;
}

/** Hatched fill of the "not covered" share: a gap in what is known, not a category. */
export const UNCOVERED_COLOR =
  "repeating-linear-gradient(135deg, color-mix(in oklab, var(--muted-foreground) 55%, transparent) 0 2px, transparent 2px 5px)";
/** Dotted, so crypto never reads as the plain "Other" share it often sits next to. */
export const CRYPTO_COLOR =
  "radial-gradient(circle, color-mix(in oklab, var(--foreground) 30%, transparent) 0.9px, transparent 1.4px) 0 0 / 4px 4px, var(--chart-stone)";

/** The fill of a synthetic row (paint it with `background`), undefined for a real category. */
export function syntheticCategoryColor(categoryId: string): string | undefined {
  if (categoryId === UNCOVERED_CATEGORY_ID) return UNCOVERED_COLOR;
  if (categoryId === CRYPTO_CATEGORY_ID) return CRYPTO_COLOR;
  return undefined;
}

/** The same, flat, where a texture cannot be painted (chart slices). */
export function syntheticCategorySolidColor(categoryId: string): string | undefined {
  if (categoryId === UNCOVERED_CATEGORY_ID) {
    return "color-mix(in oklab, var(--muted-foreground) 30%, var(--card))";
  }
  if (categoryId === CRYPTO_CATEGORY_ID) return "var(--chart-stone)";
  return undefined;
}

/** Real categories first, in their order, then the synthetic rows. */
export function syntheticLast<T extends { categoryId: string }>(rows: T[]): T[] {
  return [
    ...rows.filter((row) => !isSyntheticCategory(row.categoryId)),
    ...rows.filter((row) => isSyntheticCategory(row.categoryId)),
  ];
}

/**
 * Effective number of equal parts (inverse Herfindahl index): 1 / Σ wᵢ² over the shares wᵢ of
 * the positive values. Ten equal lines give 10; one line at 90 % and nine small ones give ~1.2.
 */
export function effectiveCount(values: number[]): number {
  const positive = values.filter((value) => Number.isFinite(value) && value > 0);
  const total = positive.reduce((sum, value) => sum + value, 0);
  if (total <= 0) return 0;
  const herfindahl = positive.reduce((sum, value) => sum + (value / total) ** 2, 0);
  return herfindahl > 0 ? 1 / herfindahl : 0;
}

/** Share (0–1) of the `n` largest values in their total. */
export function topShare(values: number[], n: number): number {
  const positive = values.filter((value) => Number.isFinite(value) && value > 0);
  const total = positive.reduce((sum, value) => sum + value, 0);
  if (total <= 0) return 0;
  const top = [...positive]
    .sort((a, b) => b - a)
    .slice(0, n)
    .reduce((sum, value) => sum + value, 0);
  return top / total;
}

export interface LineConcentration {
  /** Lines with a positive value (an asset held in several accounts counts once). */
  lines: number;
  /** Effective number of equal lines. */
  effectiveLines: number;
  /** Share (0–1) of the ten largest lines. */
  topTenShare: number;
}

/**
 * Concentration of the invested lines, one line per asset. Cash and alternative assets (a
 * house, a loan) are left out, as in the largest positions listed beside the score.
 */
export function lineConcentration(holdings: Holding[]): LineConcentration | null {
  const byAsset = new Map<string, number>();
  for (const holding of holdings) {
    if (holding.holdingType?.toLowerCase() === "cash") continue;
    if (holding.assetKind && isAlternativeAssetKind(holding.assetKind)) continue;
    const value = Number(holding.marketValue?.base);
    if (!Number.isFinite(value)) continue;
    if (value < 0) return null; // a short position has no meaningful concentration
    const key = holding.instrument?.id ?? holding.id;
    byAsset.set(key, (byAsset.get(key) ?? 0) + value);
  }
  const values = [...byAsset.values()].filter((value) => value > 0);
  if (values.length === 0) return null;
  return {
    lines: values.length,
    effectiveLines: effectiveCount(values),
    topTenShare: topShare(values, 10),
  };
}

export interface ExposureConcentration {
  /** Countries (or sectors) with a positive look-through value. */
  count: number;
  /** Effective number of equal countries (or sectors), within the covered part. */
  effective: number;
  /** Largest country (or sector) and its share (0–1) of the covered part. */
  largest: { id: string; name: string; share: number } | null;
  /** Share (0–1) of the invested value the measure rests on. */
  coveredShare: number;
}

/** Concentration over the countries or sectors whose share is known. */
export function exposureConcentration(
  breakdown: ExposureBreakdown | undefined,
  totalValue: number,
): ExposureConcentration | null {
  if (!breakdown || totalValue <= 0) return null;
  const real = breakdown.categories.filter(
    (category) => !isSyntheticCategory(category.categoryId) && category.value > 0,
  );
  if (real.length === 0) return null;
  const covered = real.reduce((sum, category) => sum + category.value, 0);
  const largest = real.reduce((best, category) => (category.value > best.value ? category : best));
  return {
    count: real.length,
    effective: effectiveCount(real.map((category) => category.value)),
    largest: {
      id: largest.categoryId,
      name: largest.categoryName,
      share: covered > 0 ? largest.value / covered : 0,
    },
    coveredShare: covered / totalValue,
  };
}

/** Days between a composition date (YYYY-MM-DD) and `today`. */
export function compositionAgeDays(
  asOf: string | null | undefined,
  today = new Date(),
): number | null {
  if (!asOf) return null;
  const date = Date.parse(`${asOf}T00:00:00Z`);
  if (Number.isNaN(date)) return null;
  const start = Date.UTC(today.getFullYear(), today.getMonth(), today.getDate());
  return Math.floor((start - date) / 86_400_000);
}

export function isStaleComposition(asOf: string | null | undefined, today = new Date()): boolean {
  const age = compositionAgeDays(asOf, today);
  return age !== null && age > STALE_AFTER_DAYS;
}

/** Contributors of several categories merged per asset, largest first (a continent's countries). */
export function mergeContributors(categories: ExposureCategory[]): ExposureContributor[] {
  const byAsset = new Map<string, ExposureContributor>();
  for (const category of categories) {
    for (const contributor of category.contributors) {
      const existing = byAsset.get(contributor.assetId);
      if (existing) existing.value += contributor.value;
      else byAsset.set(contributor.assetId, { ...contributor });
    }
  }
  return [...byAsset.values()].sort((a, b) => b.value - a.value);
}
