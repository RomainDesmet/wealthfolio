import { describe, expect, it } from "vitest";

import type { DebtLoan, DebtRatio } from "../types";
import { debtGauge, debtState, endedLoanCount, listedLoans } from "./debt-ratio";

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
  monthlyAverage: 4000,
  total: 48000,
  months: 12,
  from: "2025-01",
  to: "2025-12",
  accounts: [{ id: "checking", name: "Checking" }],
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
          income: { ...INCOME, monthlyAverage: 0, total: 0 },
          loans: [loan({})],
        }),
      ),
    ).toBe("zeroIncome");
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
