import { syntheticCategorySolidColor, syntheticLast } from "@/lib/exposure";
import type { TaxonomyAllocation } from "@/lib/types";
import { chartSliceColor } from "@wealthfolio/ui";

import type { AllocationGroup } from "../types";

/** The asset class each family stands for; "other" gathers several and has none. */
const GROUP_CLASSES: Record<Exclude<AllocationGroup, "other">, string> = {
  equity: "EQUITY",
  bonds: "FIXED_INCOME",
  cash: "CASH",
  crypto: "DIGITAL_ASSETS",
  realEstate: "REAL_ESTATE",
};

/** Families no class chart slice describes. */
export const NEUTRAL_COLOR = "color-mix(in oklab, var(--muted-foreground) 40%, var(--card))";

/**
 * Each family's color as the Overview's class chart draws its class: the same order (real
 * classes first, those held only) and the same palette, so the profile's dots match the slices
 * below them.
 */
export function allocationColors(
  assetClasses: TaxonomyAllocation | undefined,
): Partial<Record<AllocationGroup, string>> {
  const slices = syntheticLast(assetClasses?.categories ?? []).filter(
    (category) => category.value > 0,
  );
  const colors: Partial<Record<AllocationGroup, string>> = {};
  for (const [group, classId] of Object.entries(GROUP_CLASSES) as [AllocationGroup, string][]) {
    const index = slices.findIndex((category) => category.categoryId === classId);
    if (index >= 0) {
      colors[group] = syntheticCategorySolidColor(classId) ?? chartSliceColor(index);
    }
  }
  return colors;
}
