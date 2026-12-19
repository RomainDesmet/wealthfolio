import { describe, expect, it } from "vitest";
import { compositionAssignments } from "./assignments";
import type { CompositionBreakdown } from "./parse";

const breakdown: CompositionBreakdown = {
  weights: [
    { key: "US", label: "United States", percent: 70 },
    { key: "JP", label: "Japan", percent: 6 },
    { key: "AQ", label: "Antarctica", percent: 0.5 },
  ],
  unmatched: [{ label: "Others", percent: 23.5, dimension: "countries" }],
  excludedPercent: 0,
};

describe("compositionAssignments", () => {
  it("writes countries to the regions taxonomy with the import source and date", () => {
    const plan = compositionAssignments("asset-1", "countries", breakdown, "2026-11-30");
    expect(plan.taxonomyId).toBe("regions");
    expect(plan.missing).toEqual([]);
    expect(plan.assignments).toEqual([
      {
        assetId: "asset-1",
        taxonomyId: "regions",
        categoryId: "country_US",
        weight: 7000,
        source: "import",
        asOf: "2026-11-30",
      },
      {
        assetId: "asset-1",
        taxonomyId: "regions",
        categoryId: "country_JP",
        weight: 600,
        source: "import",
        asOf: "2026-11-30",
      },
      {
        assetId: "asset-1",
        taxonomyId: "regions",
        categoryId: "country_AQ",
        weight: 50,
        source: "import",
        asOf: "2026-11-30",
      },
    ]);
  });

  it("leaves a country the taxonomy lacks uncovered instead of failing the save", () => {
    const plan = compositionAssignments(
      "asset-1",
      "countries",
      breakdown,
      null,
      new Set(["country_US", "country_JP"]),
    );
    expect(plan.assignments.map((row) => row.categoryId)).toEqual(["country_US", "country_JP"]);
    expect(plan.assignments.reduce((sum, row) => sum + row.weight, 0)).toBe(7600);
    expect(plan.missing.map((weight) => weight.key)).toEqual(["AQ"]);
  });

  it("writes sectors under their GICS ids", () => {
    const plan = compositionAssignments(
      "asset-1",
      "sectors",
      { weights: [{ key: "45", label: "IT", percent: 100 }], unmatched: [], excludedPercent: 0 },
      null,
    );
    expect(plan.assignments).toEqual([
      {
        assetId: "asset-1",
        taxonomyId: "industries_gics",
        categoryId: "45",
        weight: 10000,
        source: "import",
        asOf: null,
      },
    ]);
  });
});
