import { describe, expect, it } from "vitest";

import type { AccountEnvelopeOverview, CeilingFill, EnvelopeRule, EnvelopeType } from "@/lib/types";

import {
  allowedRuleKinds,
  enteredFees,
  ruleUnit,
  factsOf,
  fillRatio,
  groupByEnvelope,
  ruleVersions,
  toDateKey,
  versionInForce,
} from "./envelope-model";

function overview(id: string, name: string, envelopeType?: EnvelopeType): AccountEnvelopeOverview {
  return {
    account: { id, name, accountType: "SECURITIES", currency: "EUR", isActive: true },
    envelope: envelopeType
      ? {
          accountId: id,
          envelopeType,
          fees: {},
          createdAt: "2026-01-01T00:00:00",
          updatedAt: "2026-01-01T00:00:00",
        }
      : null,
  };
}

const fill = (used: number | null, ceiling = 150000): CeilingFill => ({
  kind: "DEPOSIT_CEILING",
  basis: "DEPOSITS",
  ceiling,
  currency: "EUR",
  used,
  remaining: used == null ? null : ceiling - used,
  depositCount: 0,
  ruleEffectiveFrom: "2026-01-01",
});

const rule = (envelopeType: EnvelopeType, effectiveFrom: string): EnvelopeRule => ({
  envelopeType,
  kind: "BALANCE_CEILING",
  value: 1,
  effectiveFrom,
});

describe("envelope model", () => {
  it("groups confirmed accounts by envelope order, then the ones to confirm", () => {
    const groups = groupByEnvelope([
      overview("a", "Zeta", "LIVRET_A"),
      overview("b", "Beta"),
      overview("c", "Alpha", "PEA"),
      overview("d", "Gamma", "LIVRET_A"),
    ]);
    expect(groups.map((g) => g.envelopeType)).toEqual(["PEA", "LIVRET_A", null]);
    expect(groups[1].overviews.map((o) => o.account.name)).toEqual(["Gamma", "Zeta"]);
    expect(groups[2].overviews.map((o) => o.account.id)).toEqual(["b"]);
  });

  it("measures the fill only when it is known", () => {
    expect(fillRatio(fill(93000))).toBeCloseTo(0.62);
    expect(fillRatio(fill(null))).toBeNull();
    expect(fillRatio(fill(30000, 22950))).toBeGreaterThan(1);
  });

  it("lists entered fees in display order", () => {
    expect(enteredFees({ custodyFeeAmount: 0, managementFeePct: 0.5 })).toEqual([
      { key: "managementFeePct", value: 0.5 },
      { key: "custodyFeeAmount", value: 0 },
    ]);
  });

  it("strips the stored row down to its facts", () => {
    const facts = factsOf({
      accountId: "a",
      envelopeType: "ASSURANCE_VIE",
      openingDate: "2016-02-29",
      fees: { managementFeePct: 0.6 },
      createdAt: "x",
      updatedAt: "y",
    });
    expect(facts).toEqual({
      envelopeType: "ASSURANCE_VIE",
      openingDate: "2016-02-29",
      firstDepositDate: null,
      holder: null,
      fees: { managementFeePct: 0.6 },
      depositsBaseline: null,
    });
  });

  it("dates rule versions and finds the one in force", () => {
    const versions = ruleVersions([
      rule("LDDS", "2026-01-01"),
      rule("LIVRET_A", "2026-01-01"),
      rule("LIVRET_A", "2027-02-01"),
    ]);
    expect(versions.map((v) => v.effectiveFrom)).toEqual(["2027-02-01", "2026-01-01"]);
    expect(versions[1].rules.map((r) => r.envelopeType)).toEqual(["LIVRET_A", "LDDS"]);
    expect(versionInForce(versions, "2026-12-19")?.effectiveFrom).toBe("2026-01-01");
    expect(versionInForce(versions, "2027-03-01")?.effectiveFrom).toBe("2027-02-01");
    expect(versionInForce(versions, "2020-01-01")?.effectiveFrom).toBe("2026-01-01");
  });

  it("writes a local calendar date", () => {
    expect(toDateKey(new Date(2024, 1, 29))).toBe("2024-02-29");
  });
});

describe("allowedRuleKinds", () => {
  it("offers each envelope only its own rule kinds", () => {
    expect(allowedRuleKinds("PEA")).toEqual([
      "DEPOSIT_CEILING",
      "MILESTONE_YEARS",
      "INCOME_TAX_PCT",
      "SOCIAL_CHARGES_PCT",
      "INCOME_TAX_AFTER_MILESTONE_PCT",
    ]);
    expect(allowedRuleKinds("PEA")).not.toContain("COMBINED_DEPOSIT_CEILING");
    expect(allowedRuleKinds("PEA_PME")).toContain("COMBINED_DEPOSIT_CEILING");
    expect(allowedRuleKinds("LIVRET_A")).toEqual([
      "BALANCE_CEILING",
      "INCOME_TAX_PCT",
      "SOCIAL_CHARGES_PCT",
    ]);
    expect(allowedRuleKinds("ASSURANCE_VIE")).toContain("YEARLY_ALLOWANCE_COUPLE");
    expect(allowedRuleKinds("CRYPTO_WALLET")).toContain("YEARLY_SALES_EXEMPTION");
    expect(allowedRuleKinds("CTO")).toEqual(["INCOME_TAX_PCT", "SOCIAL_CHARGES_PCT"]);
    expect(allowedRuleKinds("PER")).toEqual([]);
  });
});

describe("ruleUnit", () => {
  it("counts rates in percent, milestones in years and the rest in euros", () => {
    expect(ruleUnit("INCOME_TAX_PCT")).toBe("PERCENT");
    expect(ruleUnit("SOCIAL_CHARGES_PCT")).toBe("PERCENT");
    expect(ruleUnit("MILESTONE_YEARS")).toBe("YEARS");
    expect(ruleUnit("YEARLY_ALLOWANCE_SINGLE")).toBe("EUR");
  });
});
