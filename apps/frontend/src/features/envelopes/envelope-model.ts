// Pure helpers shared by Settings > Envelopes and the account page card.
import {
  ENVELOPE_TYPES,
  type AccountEnvelope,
  type AccountEnvelopeOverview,
  type CeilingFill,
  type EnvelopeFacts,
  type EnvelopeFees,
  type EnvelopeRule,
  type EnvelopeRuleKind,
  type EnvelopeType,
} from "@/lib/types";

/** The facts of a stored envelope, as the save command takes them. */
export function factsOf(envelope: AccountEnvelope): EnvelopeFacts {
  return {
    envelopeType: envelope.envelopeType,
    openingDate: envelope.openingDate ?? null,
    firstDepositDate: envelope.firstDepositDate ?? null,
    holder: envelope.holder ?? null,
    fees: { ...envelope.fees },
    depositsBaseline: envelope.depositsBaseline ?? null,
  };
}

export function emptyFacts(envelopeType: EnvelopeType): EnvelopeFacts {
  return { envelopeType, fees: {} };
}

/**
 * The rule kinds each envelope takes, as the backend checks them: at most one
 * ceiling, and the PEA + PEA-PME ceiling set on the PEA-PME.
 */
const ALLOWED_RULE_KINDS: Partial<Record<EnvelopeType, readonly EnvelopeRuleKind[]>> = {
  PEA: ["DEPOSIT_CEILING", "MILESTONE_YEARS"],
  PEA_PME: ["COMBINED_DEPOSIT_CEILING", "MILESTONE_YEARS"],
  ASSURANCE_VIE: ["MILESTONE_YEARS"],
  PEL: ["DEPOSIT_CEILING"],
  LIVRET_A: ["BALANCE_CEILING"],
  LDDS: ["BALANCE_CEILING"],
  LEP: ["BALANCE_CEILING"],
  LIVRET_JEUNE: ["BALANCE_CEILING"],
  CEL: ["BALANCE_CEILING"],
};

export function allowedRuleKinds(envelopeType: EnvelopeType): readonly EnvelopeRuleKind[] {
  return ALLOWED_RULE_KINDS[envelopeType] ?? [];
}

/** The envelope types that take at least one rule, in the app's order. */
export const RULED_ENVELOPE_TYPES: EnvelopeType[] = ENVELOPE_TYPES.filter(
  (type) => allowedRuleKinds(type).length > 0,
);

/** Only an assurance-vie keeps a first versement date apart from its opening. */
export function usesFirstDepositDate(envelopeType: EnvelopeType): boolean {
  return envelopeType === "ASSURANCE_VIE";
}

export interface EnvelopeGroup {
  /** An envelope type, or null for the accounts still to confirm. */
  envelopeType: EnvelopeType | null;
  overviews: AccountEnvelopeOverview[];
}

/**
 * Confirmed accounts grouped by envelope in the order of ENVELOPE_TYPES, then
 * the accounts without a confirmed envelope. Within a group: by name.
 */
export function groupByEnvelope(overviews: AccountEnvelopeOverview[]): EnvelopeGroup[] {
  const byName = (a: AccountEnvelopeOverview, b: AccountEnvelopeOverview) =>
    a.account.name.localeCompare(b.account.name);
  const groups: EnvelopeGroup[] = ENVELOPE_TYPES.map((envelopeType) => ({
    envelopeType,
    overviews: overviews.filter((o) => o.envelope?.envelopeType === envelopeType).sort(byName),
  })).filter((group) => group.overviews.length > 0);
  const toConfirm = overviews.filter((o) => !o.envelope).sort(byName);
  if (toConfirm.length > 0) groups.push({ envelopeType: null, overviews: toConfirm });
  return groups;
}

/** Share of the ceiling used, 0..n (above 1 when over), or null when unknown. */
export function fillRatio(fill: CeilingFill): number | null {
  if (fill.used == null || fill.ceiling <= 0) return null;
  return fill.used / fill.ceiling;
}

export type FeeKey =
  | "managementFeePct"
  | "depositFeePct"
  | "custodyFeePct"
  | "custodyFeeAmount"
  | "arbitrationFeePct"
  | "arbitrationFeeAmount";

export const FEE_KEYS: FeeKey[] = [
  "managementFeePct",
  "depositFeePct",
  "custodyFeePct",
  "custodyFeeAmount",
  "arbitrationFeePct",
  "arbitrationFeeAmount",
];

export function isPercentFee(key: FeeKey): boolean {
  return key.endsWith("Pct");
}

/** The fees that were entered, in display order. */
export function enteredFees(fees: EnvelopeFees): { key: FeeKey; value: number }[] {
  return FEE_KEYS.flatMap((key) => {
    const value = fees[key];
    return value == null ? [] : [{ key, value }];
  });
}

/** `YYYY-MM-DD` of a local calendar date. */
export function toDateKey(date: Date): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

export interface RuleVersion {
  effectiveFrom: string;
  rules: EnvelopeRule[];
}

/** Rules grouped by date, latest first, each sorted by envelope type order. */
export function ruleVersions(rules: EnvelopeRule[]): RuleVersion[] {
  const order = (type: EnvelopeType) => ENVELOPE_TYPES.indexOf(type);
  const dates = [...new Set(rules.map((rule) => rule.effectiveFrom))].sort().reverse();
  return dates.map((effectiveFrom) => ({
    effectiveFrom,
    rules: rules
      .filter((rule) => rule.effectiveFrom === effectiveFrom)
      .sort(
        (a, b) => order(a.envelopeType) - order(b.envelopeType) || a.kind.localeCompare(b.kind),
      ),
  }));
}

/** The version in force on `today`: the latest date not after it, else the earliest. */
export function versionInForce(versions: RuleVersion[], today: string): RuleVersion | undefined {
  return versions.find((v) => v.effectiveFrom <= today) ?? versions[versions.length - 1];
}
