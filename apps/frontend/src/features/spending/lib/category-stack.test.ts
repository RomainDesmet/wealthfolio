import { describe, expect, it } from "vitest";

import {
  buildCategorySeries,
  OTHER_CATEGORY_SERIES_ID,
  stackCategoryAmounts,
  topLevelCategoryId,
  type CategoryMeta,
} from "./category-stack";
import { UNCATEGORIZED_CATEGORY_ID } from "./insight-projection";

const meta = new Map<string, CategoryMeta>([
  ["food", { name: "Food", color: "#111111", parentId: null }],
  ["restaurants", { name: "Restaurants", color: "#222222", parentId: "food" }],
  ["housing", { name: "Housing", color: "#333333", parentId: null }],
  ["travel", { name: "Travel", color: null, parentId: null }],
  ["taxes", { name: "Taxes", color: "#444444", parentId: null }],
]);
const labels = {
  uncategorized: "Uncategorized",
  other: "Other",
  uncategorizedColor: "grey",
  otherColor: "silver",
};

describe("category stack", () => {
  it("rolls subcategories up to their top-level category", () => {
    expect(topLevelCategoryId("restaurants", meta)).toBe("food");
    expect(topLevelCategoryId("unknown", meta)).toBe("unknown");
  });

  it("ranks top-level categories with their colours, falling back to the theme", () => {
    const series = buildCategorySeries(
      [
        { date: "2026-01-01", categoryId: "restaurants", amount: 30 },
        { date: "2026-01-02", categoryId: "food", amount: 20 },
        { date: "2026-01-02", categoryId: "travel", amount: 80 },
        { date: "2026-01-03", categoryId: UNCATEGORIZED_CATEGORY_ID, amount: 10 },
      ],
      meta,
      labels,
    );
    expect(series.map((s) => [s.id, s.total, s.color])).toEqual([
      ["travel", 80, "var(--chart-1)"],
      ["food", 50, "#111111"],
      [UNCATEGORIZED_CATEGORY_ID, 10, "grey"],
    ]);
    expect(series[2].label).toBe("Uncategorized");
  });

  it("gathers the smallest categories into Other past the limit", () => {
    const rows = [
      { date: "2026-01-01", categoryId: "food", amount: 40 },
      { date: "2026-01-01", categoryId: "housing", amount: 30 },
      { date: "2026-01-01", categoryId: "travel", amount: 20 },
      { date: "2026-01-02", categoryId: "taxes", amount: 10 },
    ];
    const series = buildCategorySeries(rows, meta, labels, 3);
    expect(series.map((s) => s.id)).toEqual(["food", "housing", OTHER_CATEGORY_SERIES_ID]);
    expect(series[2].total).toBe(30);

    const stacked = stackCategoryAmounts(rows, meta, series, (date) => date.slice(0, 7));
    expect(stacked.get("2026-01")).toEqual({ category0: 40, category1: 30, category2: 30 });
  });
});
