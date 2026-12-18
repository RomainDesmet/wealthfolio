import { describe, expect, it } from "vitest";

import type { BudgetCategoryRow, BudgetGroupRow } from "../types/budget";
import { UNCATEGORIZED_CATEGORY_ID } from "./insight-projection";
import {
  countsUncategorized,
  budgetForSelection,
  buildCategoryTree,
  categoryCheckState,
  checkedCategories,
  filterActivitiesForView,
  isSpendingFilterActive,
  normalizeSpendingViewFilter,
  sanitizeSpendingFilter,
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
    expect(
      spendingFilterRequest({ accountIds: ["a"], categoryIds: null, hideLinkedRefunds: false }),
    ).toEqual({
      accountIds: ["a"],
    });
  });

  it("compares selections regardless of order", () => {
    expect(
      sameSpendingFilter(
        { accountIds: ["a", "b"], categoryIds: null, hideLinkedRefunds: false },
        { accountIds: ["b", "a"], categoryIds: null, hideLinkedRefunds: false },
      ),
    ).toBe(true);
    expect(
      sameSpendingFilter(
        { accountIds: ["a"], categoryIds: null, hideLinkedRefunds: false },
        { accountIds: null, categoryIds: null, hideLinkedRefunds: false },
      ),
    ).toBe(false);
  });
});

describe("hiding linked refunds", () => {
  const hiding = { ...NO_SPENDING_FILTER, hideLinkedRefunds: true };

  it("is off by default and read from a stored filter", () => {
    expect(NO_SPENDING_FILTER.hideLinkedRefunds).toBe(false);
    expect(normalizeSpendingViewFilter({ accountIds: null, categoryIds: null })).toEqual(
      NO_SPENDING_FILTER,
    );
    expect(normalizeSpendingViewFilter({ hideLinkedRefunds: true })).toEqual(hiding);
    expect(normalizeSpendingViewFilter({ hideLinkedRefunds: "yes" }).hideLinkedRefunds).toBe(false);
  });

  it("makes the filter active and tells saved filters apart", () => {
    expect(isSpendingFilterActive(NO_SPENDING_FILTER)).toBe(false);
    expect(isSpendingFilterActive(hiding)).toBe(true);
    expect(sameSpendingFilter(hiding, NO_SPENDING_FILTER)).toBe(false);
    expect(sameSpendingFilter(hiding, { ...hiding })).toBe(true);
  });

  it("asks nothing of the report requests and survives sanitizing", () => {
    expect(spendingFilterRequest(hiding)).toEqual({});
    const stale = { accountIds: ["closed"], categoryIds: null, hideLinkedRefunds: true };
    expect(sanitizeSpendingFilter(stale, new Set(["card"]), tree)).toEqual(hiding);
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

describe("filterActivitiesForView", () => {
  // `visibleSpendingAmount` as a list narrowed to Food returns it: the meal is
  // food, the tax is not, and the mixed basket keeps only its food split line.
  const row = (id: string, accountId: string, activityType: string, visible: number) => ({
    id,
    accountId,
    activityType,
    amount: "10",
    visibleSpendingAmount: visible,
  });
  const rows = [
    row("meal", "checking", "WITHDRAWAL", 10),
    row("tax", "checking", "WITHDRAWAL", 0),
    row("basket", "checking", "WITHDRAWAL", 4),
    row("salary", "checking", "DEPOSIT", 0),
    row("card-meal", "card", "WITHDRAWAL", 10),
  ];
  const types = new Map([
    ["checking", "CASH"],
    ["card", "CREDIT_CARD"],
  ]);
  const ids = (filter: Parameters<typeof filterActivitiesForView>[1]) =>
    filterActivitiesForView(rows, filter, types).map((r) => r.id);

  it("keeps every row without a filter", () => {
    expect(ids(NO_SPENDING_FILTER)).toEqual(["meal", "tax", "basket", "salary", "card-meal"]);
  });

  it("drops other accounts' rows", () => {
    expect(ids({ accountIds: ["card"], categoryIds: null, hideLinkedRefunds: false })).toEqual([
      "card-meal",
    ]);
  });

  it("drops spending with nothing left in the categories but keeps income", () => {
    expect(ids({ accountIds: null, categoryIds: ["food"], hideLinkedRefunds: false })).toEqual([
      "meal",
      "basket",
      "salary",
      "card-meal",
    ]);
  });

  it("keeps no spending once every category is cleared", () => {
    expect(ids({ accountIds: null, categoryIds: [], hideLinkedRefunds: false })).toEqual([
      "salary",
    ]);
  });
});

describe("sanitizeSpendingFilter", () => {
  const accounts = new Set(["checking", "card"]);

  it("drops deleted accounts and merged or deleted categories", () => {
    expect(
      sanitizeSpendingFilter(
        {
          accountIds: ["checking", "closed"],
          categoryIds: ["food", "merged-away"],
          hideLinkedRefunds: false,
        },
        accounts,
        tree,
      ),
    ).toEqual({ accountIds: ["checking"], categoryIds: ["food"], hideLinkedRefunds: false });
  });

  it("counts everything again when nothing known is left", () => {
    expect(
      sanitizeSpendingFilter(
        { accountIds: ["closed"], categoryIds: ["gone"], hideLinkedRefunds: false },
        accounts,
        tree,
      ),
    ).toEqual(NO_SPENDING_FILTER);
  });

  it("returns the same filter when every id still exists", () => {
    const filter = {
      accountIds: ["card"],
      categoryIds: [UNCATEGORIZED_CATEGORY_ID],
      hideLinkedRefunds: false,
    };
    expect(sanitizeSpendingFilter(filter, accounts, tree)).toBe(filter);
    expect(sanitizeSpendingFilter(NO_SPENDING_FILTER, accounts, tree)).toBe(NO_SPENDING_FILTER);
  });
});

describe("countsUncategorized", () => {
  it("is true without a category selection or when uncategorized is selected", () => {
    expect(countsUncategorized(NO_SPENDING_FILTER)).toBe(true);
    expect(
      countsUncategorized({ accountIds: null, categoryIds: ["food"], hideLinkedRefunds: false }),
    ).toBe(false);
    expect(
      countsUncategorized({
        accountIds: null,
        categoryIds: [UNCATEGORIZED_CATEGORY_ID],
        hideLinkedRefunds: false,
      }),
    ).toBe(true);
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

describe("budgetForSelection", () => {
  const category = (categoryId: string, target: number, taxonomyId = "spending_categories") =>
    ({ taxonomyId, categoryId, target }) as BudgetCategoryRow;
  const group = (buffer: number, categories: BudgetCategoryRow[]) =>
    ({ buffer, categories }) as BudgetGroupRow;
  const rows = [
    group(50, [category("food", 300), category("taxes", 200)]),
    group(20, [category("travel", 400)]),
    group(10, [category("savings", 100, "savings_categories")]),
  ];

  it("keeps the plan's total without a selection", () => {
    const budget = budgetForSelection(rows, 980, null, tree, "spending_categories");
    expect(budget.target).toBe(980);
    expect(budget.allocations).toHaveLength(4);
  });

  it("counts whole selected categories and the buffers of groups that keep one", () => {
    // Food is whole; Taxes only through Income tax: its target leaves but its
    // group's buffer stays. Travel's group and the savings goal leave.
    const budget = budgetForSelection(
      rows,
      980,
      ["food", "income-tax"],
      tree,
      "spending_categories",
    );
    expect(budget.target).toBe(300 + 50);
    expect(budget.allocations.map((a) => a.categoryId)).toEqual(["food"]);
  });

  it("keeps a buffer for a partly selected category, without its target", () => {
    const budget = budgetForSelection(rows, 980, ["restaurants"], tree, "spending_categories");
    expect(budget.target).toBe(50);
    expect(budget.allocations).toEqual([]);
  });
});
