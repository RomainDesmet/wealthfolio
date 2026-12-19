import { describe, expect, it } from "vitest";

import { nextExcludedIncome } from "./income-categories";

const parents = {
  employment: null,
  salary: "employment",
  bonus: "employment",
  other: null,
  refunds: "other",
};

describe("nextExcludedIncome", () => {
  it("leaves a category out, and counts it again", () => {
    const out = nextExcludedIncome([], "refunds", false, parents);
    expect(out).toEqual(["refunds"]);
    expect(nextExcludedIncome(out, "refunds", true, parents)).toEqual([]);
  });

  it("leaves a parent out with its subcategories, not listed twice", () => {
    expect(nextExcludedIncome(["refunds"], "other", false, parents)).toEqual(["other"]);
    expect(nextExcludedIncome(["other"], "other", true, parents)).toEqual([]);
  });

  it("keeps the income with no category apart", () => {
    expect(nextExcludedIncome(["__uncategorized__"], "bonus", false, parents)).toEqual([
      "__uncategorized__",
      "bonus",
    ]);
  });
});
