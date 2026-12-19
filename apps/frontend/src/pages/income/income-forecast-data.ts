import type { PassiveIncomeForecast, PassiveIncomePayment } from "@/lib/types";

/** How the coming months are split: by source and certainty, or by account. */
export type ForecastLens = "source" | "account";

export interface ForecastAccount {
  id: string;
  name: string;
  total: number;
}

/** One bar per month, a key per account, the accounts biggest first. */
export function accountRows(forecast: PassiveIncomeForecast): {
  accounts: ForecastAccount[];
  rows: Record<string, string | number>[];
} {
  const totals = new Map<string, ForecastAccount>();
  for (const payment of forecast.payments) {
    const account = totals.get(payment.accountId) ?? {
      id: payment.accountId,
      name: payment.accountName,
      total: 0,
    };
    account.total += payment.amount;
    totals.set(payment.accountId, account);
  }
  const accounts = [...totals.values()].sort((a, b) => b.total - a.total);
  const rows = forecast.months.map((month) => {
    const row: Record<string, string | number> = { month: month.month };
    for (const account of accounts) row[account.id] = 0;
    for (const payment of forecast.payments) {
      if (payment.date.startsWith(month.month)) {
        row[payment.accountId] = Number(row[payment.accountId] ?? 0) + payment.amount;
      }
    }
    return row;
  });
  return { accounts, rows };
}

/** The confirmed part of a month, all sources. */
export function confirmedOf(month: PassiveIncomeForecast["months"][number]): number {
  return month.interestConfirmed + month.dividendsConfirmed;
}

/** What a payment's estimate or confirmation rests on, as an i18n key and its values. */
export type PaymentBasis =
  | { key: "recorded" }
  | { key: "announced" }
  | { key: "ex_date_passed" }
  | { key: "estimate_dividend" }
  | { key: "estimate_interest_range"; min: number; max: number }
  | { key: "estimate_interest" }
  | { key: "estimate_interest_last_range"; min: number; max: number }
  | { key: "estimate_interest_last" };

export function paymentBasis(payment: PassiveIncomePayment): PaymentBasis {
  if (payment.status === "confirmed") {
    if (payment.source === "dividend" && payment.exDate !== null) {
      return payment.amountIsKnown ? { key: "ex_date_passed" } : { key: "announced" };
    }
    return { key: "recorded" };
  }
  if (payment.source === "dividend") return { key: "estimate_dividend" };
  if (payment.pastMin !== null && payment.pastMax !== null && payment.pastMin !== payment.pastMax) {
    const key = payment.amountFromLast ? "estimate_interest_last_range" : "estimate_interest_range";
    return { key, min: payment.pastMin, max: payment.pastMax };
  }
  return { key: payment.amountFromLast ? "estimate_interest_last" : "estimate_interest" };
}
