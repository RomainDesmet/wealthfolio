import { describe, expect, it } from "vitest";

import type { TreasuryFlows } from "../types";
import { isNoticeableUnexplained, reconciliationLines, tableColumns } from "./reconciliation";

const NONE: TreasuryFlows = {
  income: 0,
  spending: 0,
  excludedSpending: 0,
  saved: 0,
  fromSavings: 0,
  internalTransfers: 0,
  other: 0,
  pending: 0,
  unexplained: 0,
};

const sum = (values: number[]) => values.reduce((total, value) => total + value, 0);

describe("reconciliationLines", () => {
  it("always shows income and spending, and the other lines only when they moved the balance", () => {
    expect(reconciliationLines(NONE).map((line) => line.key)).toEqual(["income", "spending"]);
    const lines = reconciliationLines({ ...NONE, income: 100, other: -2, unexplained: 0.001 });
    expect(lines.map((line) => line.key)).toEqual(["income", "spending", "other"]);
  });

  it("signs each line by its effect on the balance, so they add up to the change", () => {
    const flows: TreasuryFlows = {
      income: 2000,
      spending: 80,
      excludedSpending: 300,
      saved: 500,
      fromSavings: 50,
      internalTransfers: -100,
      other: 13,
      pending: 40,
      unexplained: -10,
    };
    const lines = reconciliationLines(flows);
    expect(Object.fromEntries(lines.map((line) => [line.key, line.amount]))).toEqual({
      income: 2000,
      spending: -80,
      excludedSpending: -300,
      saved: -500,
      fromSavings: 50,
      internalTransfers: -100,
      other: 13,
      pending: 40,
      unexplained: -10,
    });
    expect(sum(lines.map((line) => line.amount))).toBe(1113);
  });

  it("lists each line's activities by type, and the excluded spending by category", () => {
    const lines = reconciliationLines({ ...NONE, excludedSpending: 5, other: 1, saved: 3 });
    const byKey = Object.fromEntries(lines.map((line) => [line.key, line]));
    expect(byKey.spending.types).toContain("WITHDRAWAL");
    expect(byKey.saved.types).toEqual(["TRANSFER_OUT"]);
    expect(byKey.excludedSpending.excludedCategories).toBe(true);
    expect(byKey.excludedSpending.types).toBeUndefined();
    expect(byKey.other.types).toBeUndefined();
  });
});

describe("tableColumns", () => {
  it("keeps the Spending figures apart and gathers the rest under Other, adding up to the change", () => {
    const flows: TreasuryFlows = {
      ...NONE,
      income: 2000,
      spending: 80,
      excludedSpending: 300,
      saved: 500,
      fromSavings: 50,
      internalTransfers: -100,
      other: -2,
      pending: 40,
      unexplained: 7,
    };
    const columns = tableColumns(flows);
    expect(columns).toEqual({
      income: 2000,
      spending: -80,
      saving: -450,
      other: -362,
      unexplained: 7,
    });
    expect(sum(Object.values(columns))).toBe(1115);
  });
});

describe("isNoticeableUnexplained", () => {
  it("flags a difference from one unit of currency, either way", () => {
    expect(isNoticeableUnexplained(0.99)).toBe(false);
    expect(isNoticeableUnexplained(-1)).toBe(true);
    expect(isNoticeableUnexplained(12.5)).toBe(true);
  });
});
