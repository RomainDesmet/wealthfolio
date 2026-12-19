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

export interface IncomeBasis {
  monthlyAverage: number;
  total: number;
  months: number;
  /** YYYY-MM */
  from: string;
  to: string;
  accounts: IncomeAccount[];
}

export interface DebtRatio {
  baseCurrency: string;
  /** 0–1 and beyond; null with payments but no income. */
  ratio: number | null;
  monthlyPayments: number;
  income: IncomeBasis | null;
  /** The HCSF reference, 0.35. */
  reference: number;
  remainingCapital: number;
  loans: DebtLoan[];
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
  debt: DebtRatio;
  concentration: { lines: number; effectiveLines: number; topTenShare: number } | null;
}
