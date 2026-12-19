/**
 * Turns a parsed composition into weighted classification assignments: countries go to the
 * `regions` taxonomy (its `country_XX` nodes), sectors to the GICS sectors. They are stored like
 * any other classification, with the "import" source and the composition date.
 */
import { IMPORT_SOURCE } from "@/lib/exposure";
import type { NewAssetTaxonomyAssignment } from "@/lib/types";
import {
  toBasisPoints,
  type CompositionBreakdown,
  type CompositionDimension,
  type CompositionWeight,
} from "./parse";

export const COMPOSITION_TAXONOMY: Record<CompositionDimension, string> = {
  countries: "regions",
  sectors: "industries_gics",
};

export function compositionCategoryId(dimension: CompositionDimension, key: string): string {
  return dimension === "countries" ? `country_${key}` : key;
}

export interface CompositionAssignments {
  taxonomyId: string;
  assignments: NewAssetTaxonomyAssignment[];
  /** Recognised weights the taxonomy has no category for (left uncovered). */
  missing: CompositionWeight[];
}

/**
 * Assignments for one dimension. `knownCategoryIds` (the taxonomy's categories, when loaded)
 * keeps a weight off a category the taxonomy does not have; that weight stays uncovered.
 */
export function compositionAssignments(
  assetId: string,
  dimension: CompositionDimension,
  breakdown: CompositionBreakdown,
  asOf: string | null,
  knownCategoryIds?: ReadonlySet<string>,
): CompositionAssignments {
  const taxonomyId = COMPOSITION_TAXONOMY[dimension];
  const known = (weight: CompositionWeight) =>
    !knownCategoryIds || knownCategoryIds.has(compositionCategoryId(dimension, weight.key));
  const kept = breakdown.weights.filter(known);
  const missing = breakdown.weights.filter((weight) => !known(weight));
  const assignments = toBasisPoints(kept)
    .filter((item) => item.weight > 0)
    .map((item) => ({
      assetId,
      taxonomyId,
      categoryId: compositionCategoryId(dimension, item.key),
      weight: item.weight,
      source: IMPORT_SOURCE,
      asOf,
    }));
  return { taxonomyId, assignments, missing };
}
