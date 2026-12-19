import { SPENDING_THEME } from "@/features/spending/lib/theme";

import type { LiquidityLevel, TreasuryAccount } from "../types";
import { LIQUIDITY_LEVELS } from "../types";

/** Each level's colour: the Spending accent for everyday money, its saving green for savings. */
export const LEVEL_COLORS: Record<LiquidityLevel, string> = {
  immediate: SPENDING_THEME.deep,
  savings: "#6B8E54",
  locked: "#A07B45",
  card: "var(--destructive)",
};

/** The accounts by level, in the levels' order, the largest balance first within one. */
export function orderAccounts(accounts: TreasuryAccount[]): TreasuryAccount[] {
  return [...accounts].sort(
    (a, b) =>
      LIQUIDITY_LEVELS.indexOf(a.level) - LIQUIDITY_LEVELS.indexOf(b.level) ||
      Math.abs(b.closingBalance) - Math.abs(a.closingBalance),
  );
}

/** One colour per account: its level's, lighter for each further account of the level. */
export function accountColors(accounts: TreasuryAccount[]): Record<string, string> {
  const seen: Partial<Record<LiquidityLevel, number>> = {};
  const counts: Partial<Record<LiquidityLevel, number>> = {};
  for (const account of accounts) counts[account.level] = (counts[account.level] ?? 0) + 1;
  const colors: Record<string, string> = {};
  for (const account of orderAccounts(accounts)) {
    const index = seen[account.level] ?? 0;
    seen[account.level] = index + 1;
    const count = counts[account.level] ?? 1;
    // From the full colour down to 45 % of it, spread evenly over the level's accounts.
    const strength = count <= 1 ? 100 : Math.round(100 - (55 * index) / (count - 1));
    colors[account.id] =
      strength === 100
        ? LEVEL_COLORS[account.level]
        : `color-mix(in oklab, ${LEVEL_COLORS[account.level]} ${strength}%, var(--background))`;
  }
  return colors;
}

/** The closing balance of each level. */
export function levelTotals(accounts: TreasuryAccount[]): Record<LiquidityLevel, number> {
  const totals: Record<LiquidityLevel, number> = { immediate: 0, savings: 0, locked: 0, card: 0 };
  for (const account of accounts) totals[account.level] += account.closingBalance;
  return totals;
}

/** Money that can be spent today: current accounts, less what the cards owe. */
export const isEverydayLevel = (level: string | null) => level === "immediate" || level === "card";

/**
 * The day-end balance of the everyday accounts (current accounts and cards), one per day;
 * all the accounts when none is an everyday one.
 */
export function everydayBalances(accounts: TreasuryAccount[], days: number): number[] {
  const everyday = accounts.filter((account) => isEverydayLevel(account.level));
  const counted = everyday.length > 0 ? everyday : accounts;
  return Array.from({ length: days }, (_, i) =>
    counted.reduce((sum, account) => sum + (account.balances[i] ?? 0), 0),
  );
}
