// Plain helpers of « Fiscalité et frais »: rates, projections, grouping and
// which assets the fee scanner reads as funds.
import { useNumberFormatting } from "@wealthfolio/ui";
import { useTranslation } from "react-i18next";

import { ENVELOPE_TYPES, type Asset, type EnvelopeType } from "@/lib/types";

import type { AccountFiscal, FeeProjection, FiscalOverview } from "./fiscal-types";

export const PROJECTION_HORIZONS = [10, 20, 30] as const;
export type ProjectionHorizon = (typeof PROJECTION_HORIZONS)[number];

export function projectionFor(
  projections: FeeProjection[] | undefined,
  years: number,
): FeeProjection | undefined {
  return projections?.find((p) => p.years === years);
}

/** A rate in percent, « 12,8 % », « 0,45 % ». */
export function useRate() {
  const numbers = useNumberFormatting();
  return (pct: number, digits?: number) =>
    numbers.formatPercent(pct / 100, { digits: digits ?? rateDigits(pct) });
}

/** As many decimals as the rate has, up to 3: « 12,8 % », « 0,45 % », « 30 % ». */
export function rateDigits(pct: number): number {
  const text = String(Math.round(pct * 1000) / 1000);
  const dot = text.indexOf(".");
  return dot < 0 ? 0 : Math.min(3, text.length - dot - 1);
}

export const NO_ENVELOPE = "NONE";
export type FiscalGroupKey = EnvelopeType | typeof NO_ENVELOPE;

export interface FiscalGroup {
  key: FiscalGroupKey;
  accounts: AccountFiscal[];
  value: number;
  latentTax: number;
  yearlyFees: number;
}

/** Accounts grouped by envelope type, in the envelope list's order. */
export function groupFiscalByEnvelope(accounts: AccountFiscal[]): FiscalGroup[] {
  const groups = new Map<FiscalGroupKey, FiscalGroup>();
  for (const account of accounts) {
    const key: FiscalGroupKey = account.envelopeType ?? NO_ENVELOPE;
    const group = groups.get(key) ?? { key, accounts: [], value: 0, latentTax: 0, yearlyFees: 0 };
    group.accounts.push(account);
    group.value += account.value ?? 0;
    group.latentTax += account.tax?.total ?? 0;
    group.yearlyFees += account.fees?.yearlyTotal ?? 0;
    groups.set(key, group);
  }
  const order = (key: FiscalGroupKey) =>
    key === NO_ENVELOPE ? ENVELOPE_TYPES.length : ENVELOPE_TYPES.indexOf(key);
  return [...groups.values()]
    .map((group) => ({
      ...group,
      accounts: [...group.accounts].sort((a, b) => (b.value ?? 0) - (a.value ?? 0)),
    }))
    .sort((a, b) => order(a.key) - order(b.key));
}

const NOT_FUNDS = ["CRYPTO", "FX", "OPTION", "METAL", "BOND"];

/** Whether the asset may be a fund, as the fee scanner reads it. */
export function mayBeFund(asset: Asset | null | undefined): boolean {
  if (!asset || asset.kind === "FX") return false;
  if (asset.instrumentType && NOT_FUNDS.includes(asset.instrumentType.toUpperCase())) return false;
  const profile = asset.metadata?.profile as { quoteType?: unknown } | undefined;
  const quoteType = typeof profile?.quoteType === "string" ? profile.quoteType.toUpperCase() : null;
  return quoteType !== "EQUITY";
}

/** The provider read of every fund held, asked once per session. */
export const HELD_FUNDS_READ = "held-funds";

/** Whether a fund held has ongoing charges neither entered nor known from the provider. */
export function hasUnknownCharges(overview: FiscalOverview | undefined): boolean {
  return !!overview?.accounts.some((account) => (account.fees?.positionsUnknownValue ?? 0) > 0);
}

/** A rate as typed in a field: the locale's decimal mark, no grouping, latin digits. */
export function useRateInputText() {
  const { i18n } = useTranslation();
  return (value: number) =>
    new Intl.NumberFormat(i18n.language, {
      useGrouping: false,
      maximumFractionDigits: 4,
      numberingSystem: "latn",
    }).format(value);
}

/** How many of the costliest lines the tab lists (the server sends them all). */
export const FEE_LINES = 12;
