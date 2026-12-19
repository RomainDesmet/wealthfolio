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
  /** The retained accounts, each with one balance per `dailyBalances` day. */
  accounts: TreasuryAccount[];
  reserve: TreasuryReserve;
  /** Transfers between the user's own accounts, by month, one leg at least retained. */
  transfers: TreasuryTransfer[];
  /** Every account a transfer reaches. */
  transferAccounts: TreasuryCounterpart[];
  /** Interest, fees and taxes per calendar year the period touches, per account. */
  charges: TreasuryYearCharges[];
}

/** How readily an account's cash can be spent. */
export type LiquidityLevel = "immediate" | "savings" | "locked" | "card";

export const LIQUIDITY_LEVELS: readonly LiquidityLevel[] = [
  "immediate",
  "savings",
  "locked",
  "card",
];

export interface TreasuryAccount {
  id: string;
  name: string;
  accountType: string;
  group?: string | null;
  currency: string;
  level: LiquidityLevel;
  /** Set by the user rather than deduced from the account. */
  levelIsSet: boolean;
  balances: number[];
  closingBalance: number;
}

export interface TreasuryReservePoint {
  /** YYYY-MM */
  month: string;
  /** YYYY-MM-DD */
  date: string;
  cash: number;
  averageMonthlySpending: number;
  monthsCovered: number | null;
}

export interface TreasuryReserve {
  monthsCovered: number | null;
  cash: number;
  averageMonthlySpending: number;
  /** YYYY-MM, the complete months the average spans. */
  averageFrom: string | null;
  averageTo: string | null;
  averageMonths: number;
  history: TreasuryReservePoint[];
}

export interface TreasuryTransfer {
  /** YYYY-MM */
  month: string;
  fromAccountId: string;
  toAccountId: string;
  amount: number;
  count: number;
}

export interface TreasuryCounterpart {
  id: string;
  name: string;
  accountType: string;
  /** null for accounts without spending cash (investments, crypto). */
  level: LiquidityLevel | null;
  retained: boolean;
}

export interface TreasuryYearCharges {
  year: number;
  accountId: string;
  interest: number;
  averageBalance: number;
  /** interest / averageBalance, as observed (not annualised). */
  effectiveRate: number | null;
  fees: number;
  taxes: number;
  /** The year runs on past today. */
  partial: boolean;
}

export interface TreasurySettings {
  /** Account id → level, where the deduction was wrong. */
  liquidityLevels: Record<string, LiquidityLevel>;
  /** In the base currency; null counts only the days under zero. */
  lowBalanceThreshold: number | null;
}

export interface TreasurySettingsUpdate {
  /** Account id → level; null returns the account to its deduced level. */
  liquidityLevels?: Record<string, LiquidityLevel | null>;
  lowBalanceThreshold?: number | null;
}
