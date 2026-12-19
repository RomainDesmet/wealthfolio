import type { DebtLoan, DebtRatio, FinancialProfile, IncomeBasis } from "../types";

export const INCOME: IncomeBasis = {
  monthlyAverage: 4000,
  total: 48000,
  months: 12,
  from: "2025-01",
  to: "2025-12",
  accounts: [
    { id: "checking", name: "Everyday account" },
    { id: "savings", name: "Savings book" },
  ],
};

export function loan(overrides: Partial<DebtLoan> = {}): DebtLoan {
  return {
    id: "home",
    name: "Home loan",
    liabilityType: "mortgage",
    currency: "EUR",
    status: "active",
    remainingCapital: 150000,
    paymentAmount: 900,
    escrowAmount: 30,
    frequency: "monthly",
    monthlyPayment: 930,
    annualRate: 3.2,
    endDate: "2045-06-01",
    renewalDate: null,
    ...overrides,
  };
}

export function debt(overrides: Partial<DebtRatio> = {}): DebtRatio {
  return {
    baseCurrency: "EUR",
    ratio: null,
    monthlyPayments: 0,
    income: INCOME,
    reference: 0.35,
    remainingCapital: 0,
    loans: [],
    calculationQuality: { missingFxTransactions: 0, missingFxCurrencies: [] },
    ...overrides,
  };
}

export function profile(overrides: Partial<FinancialProfile> = {}): FinancialProfile {
  return {
    baseCurrency: "EUR",
    asOf: "2026-01-15",
    allocation: {
      totalValue: 100000,
      shares: [
        { group: "equity", value: 60000, share: 0.6 },
        { group: "cash", value: 30000, share: 0.3 },
        { group: "crypto", value: 10000, share: 0.1 },
      ],
    },
    risk: { volatility: 0.124, maxDrawdown: -0.083, from: "2025-01-15", to: "2026-01-15" },
    reserve: {
      monthsCovered: 7.4,
      cash: 22200,
      averageMonthlySpending: 3000,
      averageFrom: "2025-01",
      averageTo: "2025-12",
    },
    debt: debt(),
    concentration: { lines: 14, effectiveLines: 6.25, topTenShare: 0.92 },
    ...overrides,
  };
}
