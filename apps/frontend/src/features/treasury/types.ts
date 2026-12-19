/** Mirrors `wealthfolio_spending::treasury::model` (camelCase over the wire). */

export interface TreasuryRequest {
  /** RFC3339, the first instant of the period's first local day. */
  startDate: string;
  /** RFC3339, the last instant of the period's last local day. */
  endDate: string;
  /** Narrows the tracked spending accounts; omitted keeps them all. */
  accountIds?: string[];
}

/**
 * What moved the retained accounts' cash. `income`, `spending`, `saved` and
 * `fromSavings` are the spending report's figures for the same accounts and
 * period; the rest explains the remainder, so that
 * `closing − opening = income − spending − excludedSpending − saved + fromSavings
 *                      + internalTransfers + other + pending + unexplained`.
 */
export interface TreasuryFlows {
  income: number;
  spending: number;
  excludedSpending: number;
  saved: number;
  fromSavings: number;
  internalTransfers: number;
  other: number;
  pending: number;
  unexplained: number;
}

export interface TreasuryMonth {
  /** YYYY-MM */
  month: string;
  /** YYYY-MM-DD, clipped to the period. */
  startDate: string;
  endDate: string;
  openingBalance: number;
  closingBalance: number;
  flows: TreasuryFlows;
}

export interface TreasuryDailyBalance {
  /** YYYY-MM-DD */
  date: string;
  balance: number;
}

export interface TreasuryReport {
  baseCurrency: string;
  calculationQuality?: { missingFxTransactions: number; missingFxCurrencies: string[] };
  accountIds: string[];
  startDate: string;
  endDate: string;
  openingBalance: number;
  closingBalance: number;
  flows: TreasuryFlows;
  /** Oldest first. */
  months: TreasuryMonth[];
  dailyBalances: TreasuryDailyBalance[];
}
