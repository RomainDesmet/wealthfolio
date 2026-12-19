import { describe, expect, it } from "vitest";

import type { CategoryAllocation, TaxonomyAllocation } from "@/lib/types";

import { allocationColors } from "./profile";

function category(categoryId: string, value: number): CategoryAllocation {
  return {
    categoryId,
    categoryName: categoryId,
    color: "#000000",
    value,
    percentage: 0,
  } as CategoryAllocation;
}

function classes(categories: CategoryAllocation[]): TaxonomyAllocation {
  return { taxonomyId: "asset_classes", taxonomyName: "Asset Classes", color: "#000", categories };
}

describe("allocationColors", () => {
  it("gives each family its class's slice color, in the class chart's order", () => {
    const colors = allocationColors(
      classes([
        category("EQUITY", 600),
        category("FIXED_INCOME", 0),
        category("CASH", 300),
        category("DIGITAL_ASSETS", 100),
      ]),
    );
    // A class with nothing held takes no slice, so cash is the second color.
    expect(colors).toEqual({
      equity: "var(--chart-1)",
      cash: "var(--chart-2)",
      crypto: "var(--chart-3)",
    });
  });

  it("has no colors before the allocations arrive", () => {
    expect(allocationColors(undefined)).toEqual({});
  });
});
