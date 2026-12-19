import type { TreasuryAccount, TreasuryForecast } from "../types";

export const FORECAST_HORIZONS = [30, 60, 90] as const;
export type ForecastHorizon = (typeof FORECAST_HORIZONS)[number];

/** A day of the projection: the expected balance and the likely range around it. */
export interface ForecastPoint {
  /** YYYY-MM-DD */
  date: string;
  expected: number;
  low: number;
  high: number;
}

/** The everyday money's projection, day by day from today, over `horizon` days. */
export function forecastPoints(forecast: TreasuryForecast, horizon: number): ForecastPoint[] {
  const { everyday } = forecast;
  return forecast.dates.slice(0, horizon + 1).map((date, i) => ({
    date,
    expected: everyday.expected[i] ?? 0,
    low: everyday.low[i] ?? 0,
    high: everyday.high[i] ?? 0,
  }));
}

/** A warning that the projection takes some money under zero. */
export interface ForecastAlert {
  /** The account, or null for the everyday money as a whole. */
  accountId: string | null;
  name: string | null;
  /** YYYY-MM-DD, the first day under zero. */
  date: string;
  /** Under zero on the expected balance, not only at the range's low end. */
  expected: boolean;
}

/**
 * The accounts whose expected balance goes under zero, soonest first; then, when none
 * does, the everyday money if the low end of its range does. Cards, which owe money by
 * nature, never warn.
 */
export function forecastAlerts(
  forecast: TreasuryForecast,
  accounts: TreasuryAccount[],
): ForecastAlert[] {
  const byId = new Map(accounts.map((account) => [account.id, account]));
  const alerts: ForecastAlert[] = forecast.accounts.flatMap((projection) => {
    const account = byId.get(projection.accountId);
    if (!account || account.level === "card" || !projection.firstBelowZero) return [];
    return [
      {
        accountId: account.id,
        name: account.name,
        date: projection.firstBelowZero,
        expected: true,
      },
    ];
  });
  alerts.sort((a, b) => a.date.localeCompare(b.date));
  const possible = forecast.everyday.possiblyBelowZero;
  if (alerts.length === 0 && possible) {
    alerts.push({ accountId: null, name: null, date: possible, expected: false });
  }
  return alerts;
}
