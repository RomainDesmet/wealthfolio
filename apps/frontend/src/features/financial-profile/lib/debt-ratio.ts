import type { DebtLoan, DebtRatio } from "../types";

/** The gauge runs to at least 50 %, further when the ratio goes beyond. */
const GAUGE_MIN_SPAN = 0.5;

export interface DebtGauge {
  /** Where the bar ends, 0–100 (% of the gauge's width). */
  fill: number;
  /** Where the reference mark sits, 0–100. */
  mark: number;
  /** The ratio the gauge's right end stands for. */
  span: number;
}

/** A ratio and its reference laid on one scale, so both always fit. */
export function debtGauge(ratio: number, reference: number): DebtGauge {
  const span = Math.max(GAUGE_MIN_SPAN, reference * 1.25, ratio * 1.1);
  const position = (value: number) => Math.min(100, Math.max(0, (value / span) * 100));
  return { fill: position(ratio), mark: position(reference), span };
}

/** The loans worth a row: the ones that weigh in the ratio or have capital left. */
export function listedLoans(debt: DebtRatio): DebtLoan[] {
  return debt.loans.filter((loan) => loan.status !== "ended" || loan.remainingCapital > 0);
}

/** Paid-off loans, only counted. */
export function endedLoanCount(debt: DebtRatio): number {
  return debt.loans.length - listedLoans(debt).length;
}

export type DebtState =
  /** No liability at all. */
  | "none"
  /** Liabilities, all paid off: nothing owed, 0 %. */
  | "paidOff"
  /** Open liabilities, but none with a payment to count (no schedule, no rate): not measured. */
  | "noPayment"
  /** A ratio to show. */
  | "ratio"
  /** Payments, but no income known to divide them by. */
  | "noIncome"
  /** Payments, and income known to be nil over the period. */
  | "zeroIncome";

export function debtState(debt: DebtRatio): DebtState {
  if (debt.loans.length === 0) return "none";
  if (debt.loans.every((loan) => loan.status === "ended")) return "paidOff";
  if (debt.monthlyPayments <= 0) return "noPayment";
  if (debt.ratio != null) return "ratio";
  return debt.income ? "zeroIncome" : "noIncome";
}

/** The months whose income stands out from the median: more than half again, or under half. */
export function isUnusualMonth(income: number, median: number): boolean {
  if (median <= 0) return income > 0;
  return income > median * 1.5 || income < median * 0.5;
}
