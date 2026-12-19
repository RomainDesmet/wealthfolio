import { describe, expect, it } from "vitest";
import {
  compositionAgeDays,
  effectiveCount,
  exposureConcentration,
  isStaleComposition,
  lineConcentration,
  mergeContributors,
  syntheticCategoryColor,
  syntheticCategorySolidColor,
  syntheticLast,
  topShare,
} from "./exposure";
import type { ExposureBreakdown, Holding } from "@/lib/types";

function holding(id: string, value: number, type = "security"): Holding {
  return {
    id,
    holdingType: type,
    instrument: type === "cash" ? undefined : { id },
    marketValue: { base: value, local: value },
  } as unknown as Holding;
}

describe("concentration math", () => {
  it("counts equal parts as themselves", () => {
    expect(effectiveCount([10, 10, 10, 10])).toBeCloseTo(4, 10);
    expect(effectiveCount([5])).toBe(1);
    expect(effectiveCount([])).toBe(0);
  });

  it("weighs a dominant line down to about one", () => {
    // 91 % + nine lines of 1 %: 1 / (0.8281 + 9 × 0.0001) ≈ 1.21
    expect(effectiveCount([91, 1, 1, 1, 1, 1, 1, 1, 1, 1])).toBeCloseTo(1 / 0.829, 10);
  });

  it("ignores zero, negative and non-finite values", () => {
    expect(effectiveCount([50, 50, 0, -10, Number.NaN])).toBeCloseTo(2, 10);
  });

  it("measures the top-N share", () => {
    expect(topShare([40, 30, 20, 10], 2)).toBeCloseTo(0.7, 10);
    expect(topShare([1, 1], 10)).toBe(1);
    expect(topShare([], 10)).toBe(0);
  });
});

describe("lineConcentration", () => {
  it("merges an asset held in two accounts and leaves cash out", () => {
    const result = lineConcentration([
      holding("A", 30),
      holding("A", 30),
      holding("B", 40),
      holding("cash-eur", 1000, "cash"),
    ]);
    expect(result).toEqual({
      lines: 2,
      effectiveLines: 1 / (0.6 ** 2 + 0.4 ** 2),
      topTenShare: 1,
    });
  });

  it("gives up on short positions and empty portfolios", () => {
    expect(lineConcentration([holding("A", 10), holding("B", -5)])).toBeNull();
    expect(lineConcentration([])).toBeNull();
  });
});

describe("exposureConcentration", () => {
  const breakdown: ExposureBreakdown = {
    taxonomyId: "regions",
    coveredValue: 80,
    uncoveredValue: 15,
    cryptoValue: 5,
    categories: [
      {
        categoryId: "country_US",
        categoryName: "United States",
        color: "",
        value: 60,
        percentage: 60,
        contributors: [],
      },
      {
        categoryId: "country_JP",
        categoryName: "Japan",
        color: "",
        value: 20,
        percentage: 20,
        contributors: [],
      },
      {
        categoryId: "__UNKNOWN__",
        categoryName: "Unknown",
        color: "",
        value: 15,
        percentage: 15,
        contributors: [],
      },
      {
        categoryId: "__CRYPTO__",
        categoryName: "Crypto",
        color: "",
        value: 5,
        percentage: 5,
        contributors: [],
      },
    ],
  };

  it("measures the covered countries only and says how much they cover", () => {
    const result = exposureConcentration(breakdown, 100)!;
    expect(result.count).toBe(2);
    expect(result.effective).toBeCloseTo(1 / (0.75 ** 2 + 0.25 ** 2), 10);
    expect(result.largest).toEqual({ id: "country_US", name: "United States", share: 0.75 });
    expect(result.coveredShare).toBeCloseTo(0.8, 10);
  });

  it("has nothing to say without covered categories", () => {
    expect(
      exposureConcentration({ ...breakdown, categories: breakdown.categories.slice(2) }, 100),
    ).toBeNull();
    expect(exposureConcentration(undefined, 100)).toBeNull();
  });
});

describe("composition age", () => {
  const today = new Date(2026, 11, 19);

  it("counts days and flags compositions older than six months", () => {
    expect(compositionAgeDays("2026-12-01", today)).toBe(18);
    expect(isStaleComposition("2026-12-01", today)).toBe(false);
    expect(isStaleComposition("2026-05-01", today)).toBe(true);
    expect(isStaleComposition(null, today)).toBe(false);
  });
});

describe("mergeContributors", () => {
  it("adds an asset's parts across countries", () => {
    const merged = mergeContributors([
      {
        categoryId: "country_FR",
        categoryName: "France",
        color: "",
        value: 30,
        percentage: 30,
        contributors: [
          { assetId: "A", symbol: "A", name: "Fund A", value: 20 },
          { assetId: "B", symbol: "B", name: "Fund B", value: 10 },
        ],
      },
      {
        categoryId: "country_DE",
        categoryName: "Germany",
        color: "",
        value: 15,
        percentage: 15,
        contributors: [{ assetId: "B", symbol: "B", name: "Fund B", value: 15 }],
      },
    ]);
    expect(merged.map((row) => [row.assetId, row.value])).toEqual([
      ["B", 25],
      ["A", 20],
    ]);
  });
});

describe("synthetic rows", () => {
  it("puts crypto and the not-covered share after the categories, in their order", () => {
    const rows = [
      { categoryId: "R10" },
      { categoryId: "__CRYPTO__" },
      { categoryId: "R20" },
      { categoryId: "__UNKNOWN__" },
    ];
    expect(syntheticLast(rows).map((row) => row.categoryId)).toEqual([
      "R10",
      "R20",
      "__CRYPTO__",
      "__UNKNOWN__",
    ]);
  });

  it("gives them their own fills and leaves real categories to the palette", () => {
    expect(syntheticCategoryColor("__UNKNOWN__")).toContain("repeating-linear-gradient");
    expect(syntheticCategoryColor("__CRYPTO__")).toContain("radial-gradient");
    expect(syntheticCategoryColor("R10")).toBeUndefined();
    // Chart slices cannot take a texture: a plain colour each, still apart from the palette.
    expect(syntheticCategorySolidColor("__CRYPTO__")).toBe("var(--chart-stone)");
    expect(syntheticCategorySolidColor("__UNKNOWN__")).toMatch(/^color-mix/);
    expect(syntheticCategorySolidColor("R10")).toBeUndefined();
  });
});
