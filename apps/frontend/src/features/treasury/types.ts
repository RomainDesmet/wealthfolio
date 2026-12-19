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
  /** The next weeks from today, whatever the period. */
  forecast: TreasuryForecast;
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
  /** Interest over the year's average balance, as observed (not annualised). */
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
  /** Recurring operations found wrongly, left out of the forecast. */
  dismissedRecurrences: string[];
  /** Income categories left out of the debt ratio's income; `__uncategorized__` included. */
  debtRatioExcludedIncome: string[];
}

export interface TreasurySettingsUpdate {
  /** Account id → level; null returns the account to its deduced level. */
  liquidityLevels?: Record<string, LiquidityLevel | null>;
  lowBalanceThreshold?: number | null;
  /** Recurring operations to leave out of the forecast, added to those already left out. */
  dismissRecurrences?: string[];
  /** Recurring operations to take back into the forecast. */
  restoreRecurrences?: string[];
  /** Replaces the income categories left out of the debt ratio's income. */
  debtRatioExcludedIncome?: string[];
}

export type RecurrenceCadence = "weekly" | "monthly" | "quarterly" | "semiAnnual" | "yearly";

/** The balance of the retained accounts over the next weeks: a projection, with its range. */
export interface TreasuryForecast {
  /** YYYY-MM-DD, today: the first of `dates`. */
  startDate: string;
  /** One per day, today first. */
  dates: string[];
  /** The everyday accounts together (all the accounts when none is one), with the range. */
  everyday: TreasuryForecastPath;
  /** Each account's expected path, for the warnings. */
  accounts: TreasuryAccountForecast[];
  /** Every rhythm found, dismissed ones included. */
  recurrences: TreasuryRecurrence[];
  /** The expected occurrences of the rhythms not dismissed, soonest first. */
  operations: TreasuryExpectedOperation[];
}

/** A projected balance, aligned with the forecast's dates. */
export interface TreasuryForecastPath {
  accountIds: string[];
  expected: number[];
  /** Eight windows in ten of the past year stayed between `low` and `high`. */
  low: number[];
  high: number[];
  /** False when the history is too short for a range. */
  ranged: boolean;
  /** First day the range's low end is under zero. */
  possiblyBelowZero: string | null;
}

export interface TreasuryAccountForecast {
  accountId: string;
  expected: number[];
  /** First day the expected balance is under zero (never for a card). */
  firstBelowZero: string | null;
}

export interface TreasuryRecurrence {
  id: string;
  accountId: string;
  label: string;
  cadence: RecurrenceCadence;
  /** Median amount, signed. */
  amount: number;
}

export interface TreasuryExpectedOperation {
  date: string;
  recurrenceId: string;
  accountId: string;
  label: string;
  amount: number;
}
