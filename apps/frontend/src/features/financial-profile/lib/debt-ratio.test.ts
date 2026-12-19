import { describe, expect, it } from "vitest";

import type { DebtLoan, DebtRatio } from "../types";
import { debtGauge, debtState, endedLoanCount, isUnusualMonth, listedLoans } from "./debt-ratio";

function loan(overrides: Partial<DebtLoan>): DebtLoan {
  return {
    id: "loan",
    name: "Loan",
    liabilityType: "mortgage",
    currency: "EUR",
    status: "active",
    remainingCapital: 1000,
    paymentAmount: 100,
    escrowAmount: 0,
    frequency: "monthly",
    monthlyPayment: 100,
    annualRate: 3,
    endDate: "2040-01-01",
    renewalDate: null,
    ...overrides,
  };
}

function debt(overrides: Partial<DebtRatio>): DebtRatio {
  return {
    baseCurrency: "EUR",
    ratio: null,
    monthlyPayments: 0,
    income: null,
    reference: 0.35,
    remainingCapital: 0,
    loans: [],
    calculationQuality: { missingFxTransactions: 0, missingFxCurrencies: [] },
    ...overrides,
  };
}

const INCOME = {
  monthly: 4000,
  months: [{ month: "2025-01", income: 4000, totalIncome: 4000 }],
  from: "2025-01",
  to: "2025-01",
  accounts: [{ id: "checking", name: "Checking" }],
  excludedCategories: [],
};

describe("debtGauge", () => {
  it("keeps the reference inside a gauge that spans at least half the income", () => {
    const gauge = debtGauge(0.1, 0.35);
    expect(gauge.span).toBe(0.5);
    expect(gauge.fill).toBeCloseTo(20);
    expect(gauge.mark).toBeCloseTo(70);
  });

  it("widens past a ratio above the scale, so the bar never overflows", () => {
    const gauge = debtGauge(0.8, 0.35);
    expect(gauge.span).toBeCloseTo(0.88);
    expect(gauge.fill).toBeLessThan(100);
    expect(gauge.mark).toBeCloseTo((0.35 / 0.88) * 100);
  });
});

describe("debtState", () => {
  it("tells no liability from liabilities with nothing to pay", () => {
    expect(debtState(debt({}))).toBe("none");
    expect(debtState(debt({ loans: [loan({ status: "noSchedule", monthlyPayment: null })] }))).toBe(
      "noPayment",
    );
  });

  it("shows a ratio when there is one", () => {
    expect(
      debtState(debt({ ratio: 0.25, monthlyPayments: 1000, income: INCOME, loans: [loan({})] })),
    ).toBe("ratio");
  });

  it("tells unknown income from income known to be nil", () => {
    expect(debtState(debt({ monthlyPayments: 100, loans: [loan({})] }))).toBe("noIncome");
    expect(
      debtState(
        debt({
          monthlyPayments: 100,
          income: { ...INCOME, monthly: 0 },
          loans: [loan({})],
        }),
      ),
    ).toBe("zeroIncome");
  });
});

describe("debtState of loans all paid off", () => {
  it("reads 0 % only when nothing is owed, not when payments are unknown", () => {
    expect(
      debtState(debt({ ratio: 0, loans: [loan({ status: "ended", remainingCapital: 0 })] })),
    ).toBe("paidOff");
    // Open, with no payment known: the service sends no ratio, the card says not measured.
    expect(debtState(debt({ ratio: null, loans: [loan({ monthlyPayment: null })] }))).toBe(
      "noPayment",
    );
  });
});

describe("isUnusualMonth", () => {
  it("marks the months far from the median", () => {
    expect(isUnusualMonth(30000, 2500)).toBe(true);
    expect(isUnusualMonth(1000, 2500)).toBe(true);
    expect(isUnusualMonth(2700, 2500)).toBe(false);
    expect(isUnusualMonth(0, 0)).toBe(false);
  });
});

describe("listedLoans", () => {
  it("lists active and unscheduled loans and only counts the paid-off ones", () => {
    const value = debt({
      loans: [
        loan({ id: "home" }),
        loan({ id: "card", status: "noSchedule" }),
        loan({ id: "car", status: "ended", remainingCapital: 0 }),
        loan({ id: "old", status: "ended", remainingCapital: 0 }),
      ],
    });
    expect(listedLoans(value).map((l) => l.id)).toEqual(["home", "card"]);
    expect(endedLoanCount(value)).toBe(2);
  });

  it("keeps a loan past its end date while capital is still owed", () => {
    const value = debt({ loans: [loan({ id: "late", status: "ended", remainingCapital: 50 })] });
    expect(listedLoans(value).map((l) => l.id)).toEqual(["late"]);
    expect(endedLoanCount(value)).toBe(0);
  });
});
