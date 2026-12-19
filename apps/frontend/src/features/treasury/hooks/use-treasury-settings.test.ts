import { describe, expect, it } from "vitest";

import type { TreasurySettings } from "../types";
import { applyTreasurySettings } from "./use-treasury-settings";

const SAVED: TreasurySettings = {
  liquidityLevels: { savings: "savings" },
  lowBalanceThreshold: 200,
  dismissedRecurrences: ["elsewhere", "gym"],
  debtRatioExcludedIncome: ["cat_income_refunds"],
};

describe("applyTreasurySettings", () => {
  it("replaces the income left out of the debt ratio, and keeps it when the change omits it", () => {
    expect(
      applyTreasurySettings(SAVED, {
        debtRatioExcludedIncome: ["__uncategorized__", "cat_income_other"],
      }),
    ).toEqual({ ...SAVED, debtRatioExcludedIncome: ["__uncategorized__", "cat_income_other"] });
    expect(
      applyTreasurySettings(SAVED, { lowBalanceThreshold: 100 }).debtRatioExcludedIncome,
    ).toEqual(["cat_income_refunds"]);
  });

  it("adds and removes dismissed operations one by one, keeping the others", () => {
    expect(applyTreasurySettings(SAVED, { dismissRecurrences: ["rent"] })).toEqual({
      ...SAVED,
      dismissedRecurrences: ["elsewhere", "gym", "rent"],
    });
    expect(applyTreasurySettings(SAVED, { restoreRecurrences: ["gym"] })).toEqual({
      ...SAVED,
      dismissedRecurrences: ["elsewhere"],
    });
  });

  it("sets or clears a level and the threshold, and leaves what the change omits", () => {
    expect(
      applyTreasurySettings(SAVED, {
        liquidityLevels: { savings: null, checking: "immediate" },
        lowBalanceThreshold: null,
      }),
    ).toEqual({
      liquidityLevels: { checking: "immediate" },
      lowBalanceThreshold: null,
      dismissedRecurrences: ["elsewhere", "gym"],
      debtRatioExcludedIncome: ["cat_income_refunds"],
    });
    expect(applyTreasurySettings(SAVED, {})).toEqual(SAVED);
  });
});
