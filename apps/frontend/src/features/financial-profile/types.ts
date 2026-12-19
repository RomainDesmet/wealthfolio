/** Mirrors `wealthfolio_spending::financial_profile::model` (camelCase over the wire). */

export type LoanFrequency = "monthly" | "biweekly" | "accelerated_biweekly";

export type DebtLoanStatus = "active" | "ended" | "noSchedule";

export interface DebtLoan {
  id: string;
  name: string;
  /** mortgage, auto_loan… as stored. */
  liabilityType: string | null;
  /** The loan's own currency, for the native amounts below. */
  currency: string;
  status: DebtLoanStatus;
  remainingCapital: number;
  /** Principal and interest per payment, in `currency`. */
  paymentAmount: number | null;
  /** Taxes and insurance paid with each payment, in `currency`. */
  escrowAmount: number;
  frequency: LoanFrequency | null;
  /** Payment and escrow as a monthly amount, in the base currency. */
  monthlyPayment: number | null;
  /** Percent as entered (3.5 is 3.5 %). */
  annualRate: number | null;
  /** YYYY-MM-DD */
  endDate: string | null;
  renewalDate: string | null;
}

export interface IncomeAccount {
  id: string;
  name: string;
}

export interface IncomeMonth {
  /** YYYY-MM */
  month: string;
  /** The income counted, in the base currency. */
  income: number;
  /** The Spending report's income, the categories left out included. */
  totalIncome: number;
}

/** Income-category id that stands for the income with no category. */
export const UNCATEGORIZED_INCOME = "__uncategorized__";

export interface IncomeBasis {
  /** The median of the complete months' counted income. */
  monthly: number;
  /** The complete months, oldest first. */
  months: IncomeMonth[];
  /** YYYY-MM */
  from: string;
  to: string;
  accounts: IncomeAccount[];
  /** Income categories left out; `UNCATEGORIZED_INCOME` for the income with no category. */
  excludedCategories: string[];
}

export interface DebtRatio {
  baseCurrency: string;
  /**
   * 0–1 and beyond. 0 only without an open liability; null when not measured: no income
   * to divide by, or open liabilities none of whose payments counts.
   */
  ratio: number | null;
  monthlyPayments: number;
  income: IncomeBasis | null;
  /** The HCSF reference, 0.35. */
  reference: number;
  remainingCapital: number;
  loans: DebtLoan[];
  /** The loans' and the income's missing exchange rates. */
  calculationQuality: { missingFxTransactions: number; missingFxCurrencies: string[] };
}

export type AllocationGroup = "equity" | "bonds" | "cash" | "crypto" | "realEstate" | "other";

export interface AllocationShare {
  group: AllocationGroup;
  value: number;
  /** 0–1 */
  share: number;
}

export interface FinancialProfile {
  baseCurrency: string;
  asOf: string;
  allocation: { totalValue: number; shares: AllocationShare[] } | null;
  risk: {
    /** Annualised, 0–1. */
    volatility: number | null;
    /** Negative, 0 to −1. */
    maxDrawdown: number | null;
    from: string | null;
    to: string | null;
  } | null;
  reserve: {
    monthsCovered: number | null;
    cash: number;
    averageMonthlySpending: number;
    averageFrom: string | null;
    averageTo: string | null;
  } | null;
  /** null when the liabilities cannot be read. */
  debt: DebtRatio | null;
  concentration: { lines: number; effectiveLines: number; topTenShare: number } | null;
}
