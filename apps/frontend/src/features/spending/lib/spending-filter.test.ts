import { describe, expect, it } from "vitest";

import { UNCATEGORIZED_CATEGORY_ID } from "./insight-projection";
import {
  activityInCategorySelection,
  buildCategoryTree,
  categoryCheckState,
  checkedCategories,
  expandCategorySelection,
  filterActivitiesForView,
  NO_SPENDING_FILTER,
  sameSpendingFilter,
  spendingFilterRequest,
  toggleAccountSelection,
  toggleCategorySelection,
  uncheckedCategoryTops,
} from "./spending-filter";

const tree = buildCategoryTree([
  { id: "food", parentId: null },
  { id: "restaurants", parentId: "food" },
  { id: "groceries", parentId: "food" },
  { id: "taxes", parentId: null },
  { id: "income-tax", parentId: "taxes" },
  { id: "travel", parentId: null },
]);

describe("spending filter requests", () => {
  it("leaves out what keeps everything", () => {
    expect(spendingFilterRequest(NO_SPENDING_FILTER)).toEqual({});
    expect(spendingFilterRequest({ accountIds: ["a"], categoryIds: null })).toEqual({
      accountIds: ["a"],
    });
  });

  it("compares selections regardless of order", () => {
    expect(
      sameSpendingFilter(
        { accountIds: ["a", "b"], categoryIds: null },
        { accountIds: ["b", "a"], categoryIds: null },
      ),
    ).toBe(true);
    expect(
      sameSpendingFilter(
        { accountIds: ["a"], categoryIds: null },
        { accountIds: null, categoryIds: null },
      ),
    ).toBe(false);
  });
});

describe("toggleAccountSelection", () => {
  it("starts from every account and returns to all when complete again", () => {
    const one = toggleAccountSelection(null, "b", ["a", "b"]);
    expect(one).toEqual(["a"]);
    expect(toggleAccountSelection(one, "b", ["a", "b"])).toBeNull();
  });
});

describe("category tree selection", () => {
  it("unchecking a whole category from everything keeps the rest compact", () => {
    expect(toggleCategorySelection(null, "taxes", tree)).toEqual([
      "food",
      "travel",
      UNCATEGORIZED_CATEGORY_ID,
    ]);
  });

  it("unchecking a child leaves its parent partly checked", () => {
    const selection = toggleCategorySelection(null, "restaurants", tree);
    expect(selection).toEqual(["groceries", "taxes", "travel", UNCATEGORIZED_CATEGORY_ID]);
    const checked = checkedCategories(selection, tree);
    expect(categoryCheckState("food", checked, tree)).toBe("indeterminate");
    expect(categoryCheckState("groceries", checked, tree)).toBe("checked");
    expect(categoryCheckState("restaurants", checked, tree)).toBe("unchecked");
  });

  it("checking the last child checks its parent", () => {
    const selection = toggleCategorySelection(["groceries"], "restaurants", tree);
    expect(selection).toEqual(["food"]);
  });

  it("checking a parent checks its children", () => {
    const checked = checkedCategories(["taxes"], tree);
    expect(categoryCheckState("income-tax", checked, tree)).toBe("checked");
  });

  it("selecting everything again means no category filter", () => {
    const selection = toggleCategorySelection(null, "travel", tree);
    expect(toggleCategorySelection(selection, "travel", tree)).toBeNull();
  });

  it("drops ids that left the taxonomy", () => {
    expect(toggleCategorySelection(["gone", "travel"], "taxes", tree)).toEqual(["taxes", "travel"]);
  });
});

describe("activityInCategorySelection", () => {
  const counted = expandCategorySelection(["food"], tree);
  const assignment = (categoryId: string) => ({ taxonomyId: "spending_categories", categoryId });

  it("matches a subcategory through its selected parent", () => {
    expect(
      activityInCategorySelection(
        { assignments: [assignment("restaurants")] },
        counted,
        "spending_categories",
      ),
    ).toBe(true);
    expect(
      activityInCategorySelection(
        { assignments: [assignment("income-tax")] },
        counted,
        "spending_categories",
      ),
    ).toBe(false);
  });

  it("reads split lines before the assignment", () => {
    expect(
      activityInCategorySelection(
        { assignments: [assignment("taxes")], splits: [assignment("groceries")] },
        counted,
        "spending_categories",
      ),
    ).toBe(true);
  });

  it("keeps uncategorized rows only when uncategorized is selected", () => {
    expect(activityInCategorySelection({}, counted, "spending_categories")).toBe(false);
    expect(
      activityInCategorySelection(
        {},
        expandCategorySelection([UNCATEGORIZED_CATEGORY_ID], tree),
        "spending_categories",
      ),
    ).toBe(true);
  });
});

describe("filterActivitiesForView", () => {
  const row = (id: string, accountId: string, activityType: string, categoryId?: string) => ({
    id,
    accountId,
    activityType,
    amount: "10",
    assignments: categoryId ? [{ taxonomyId: "spending_categories", categoryId }] : [],
  });
  const rows = [
    row("meal", "checking", "WITHDRAWAL", "restaurants"),
    row("tax", "checking", "WITHDRAWAL", "income-tax"),
    row("salary", "checking", "DEPOSIT"),
    row("card-meal", "card", "WITHDRAWAL", "groceries"),
  ];
  const types = new Map([
    ["checking", "CASH"],
    ["card", "CREDIT_CARD"],
  ]);
  const ids = (filter: Parameters<typeof filterActivitiesForView>[1]) =>
    filterActivitiesForView(rows, filter, tree, types, "spending_categories").map((r) => r.id);

  it("keeps every row without a filter", () => {
    expect(ids(NO_SPENDING_FILTER)).toEqual(["meal", "tax", "salary", "card-meal"]);
  });

  it("drops other accounts' rows", () => {
    expect(ids({ accountIds: ["card"], categoryIds: null })).toEqual(["card-meal"]);
  });

  it("drops spending outside the categories but keeps income", () => {
    expect(ids({ accountIds: null, categoryIds: ["food"] })).toEqual([
      "meal",
      "salary",
      "card-meal",
    ]);
  });
});

describe("uncheckedCategoryTops", () => {
  it("names a left-out parent once and partly kept parents by their left-out children", () => {
    expect(uncheckedCategoryTops(null, tree)).toEqual([]);
    expect(
      uncheckedCategoryTops(["restaurants", "travel", UNCATEGORIZED_CATEGORY_ID], tree),
    ).toEqual(["groceries", "taxes"]);
  });
});
