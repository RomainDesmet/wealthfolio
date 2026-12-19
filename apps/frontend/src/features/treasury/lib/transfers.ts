import type { LiquidityLevel, TreasuryCounterpart, TreasuryTransfer } from "../types";
import { isEverydayLevel } from "./levels";

/** Where an account's money sits, for transfers: its cash level, or investments. */
export type FlowBucket = LiquidityLevel | "investments";

export const bucketOf = (account: TreasuryCounterpart | undefined): FlowBucket =>
  account?.level ?? "investments";

/** A month of transfers between everyday money and the rest. */
export interface TransferMonth {
  /** YYYY-MM */
  month: string;
  /** Out of the everyday accounts (current accounts, cards), by destination. */
  toSavings: number;
  toLocked: number;
  toInvestments: number;
  /** Back into the everyday accounts from savings or investments, negative. */
  back: number;
}

/**
 * Each month's transfers between the everyday accounts and the savings, locked savings and
 * investments; moves among everyday accounts, or among the others, are left out (they are
 * in `transferPairs`).
 */
export function transferMonths(
  transfers: TreasuryTransfer[],
  accounts: TreasuryCounterpart[],
  months: string[],
): TransferMonth[] {
  const byId = new Map(accounts.map((account) => [account.id, account]));
  const rows = new Map<string, TransferMonth>(
    months.map((month) => [month, { month, toSavings: 0, toLocked: 0, toInvestments: 0, back: 0 }]),
  );
  for (const transfer of transfers) {
    const from = bucketOf(byId.get(transfer.fromAccountId));
    const to = bucketOf(byId.get(transfer.toAccountId));
    const row = rows.get(transfer.month);
    if (!row || isEverydayLevel(from) === isEverydayLevel(to)) continue;
    if (isEverydayLevel(from)) {
      if (to === "savings") row.toSavings += transfer.amount;
      else if (to === "locked") row.toLocked += transfer.amount;
      else row.toInvestments += transfer.amount;
    } else {
      row.back -= transfer.amount;
    }
  }
  return [...rows.values()];
}

/** The transfers from one account to another over the period. */
export interface TransferPair {
  fromAccountId: string;
  toAccountId: string;
  amount: number;
  count: number;
}

/** Every pair of accounts money moved between over the period, the largest first. */
export function transferPairs(transfers: TreasuryTransfer[]): TransferPair[] {
  const pairs = new Map<string, TransferPair>();
  for (const transfer of transfers) {
    const key = `${transfer.fromAccountId}\u0000${transfer.toAccountId}`;
    const pair = pairs.get(key);
    if (pair) {
      pair.amount += transfer.amount;
      pair.count += transfer.count;
    } else {
      pairs.set(key, {
        fromAccountId: transfer.fromAccountId,
        toAccountId: transfer.toAccountId,
        amount: transfer.amount,
        count: transfer.count,
      });
    }
  }
  return [...pairs.values()].sort((a, b) => b.amount - a.amount);
}
