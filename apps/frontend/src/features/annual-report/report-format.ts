// Mise en forme du bilan : montants arrondis à l'unité, pourcentages à une décimale, dates
// courtes, et le masquage du mode discret (sauf quand on a choisi d'imprimer les montants).
import { useAmountFormatting, useDateFormatting, useNumberFormatting } from "@wealthfolio/ui";
import { useCallback, useContext, useMemo } from "react";

import { ReportAmountsHiddenContext } from "./report-amounts-hidden-context";

export const HIDDEN_AMOUNT = "••••";

export function useReportAmountsHidden() {
  return useContext(ReportAmountsHiddenContext);
}

export interface ReportFormat {
  hidden: boolean;
  /** « 12 345 € », masqué en mode discret. */
  money: (
    value: number | null | undefined,
    currency: string,
    options?: { signed?: boolean },
  ) => string;
  /** « 12 k€ » pour les axes. */
  compact: (value: number, currency: string) => string;
  /** Ratio vers « 4,5 % » ; `signed` ajoute le signe. */
  percent: (
    ratio: number | null | undefined,
    options?: { signed?: boolean; digits?: number },
  ) => string;
  /** Un nombre, une décimale. */
  decimal: (value: number) => string;
  /** « 31/12/2025 ». */
  date: (iso: string) => string;
  /** « 19/12 ». */
  dayMonth: (iso: string) => string;
  /** « 31 décembre 2025 ». */
  longDate: (iso: string) => string;
  /** « janv. » pour « 2025-01 ». */
  shortMonth: (month: string) => string;
  /** « janvier 2025 ». */
  longMonth: (month: string) => string;
}

const DASH = "—";

export function useReportFormat(): ReportFormat {
  const hidden = useReportAmountsHidden();
  const amounts = useAmountFormatting();
  const numbers = useNumberFormatting();
  const dates = useDateFormatting();

  const money = useCallback<ReportFormat["money"]>(
    (value, currency, options) => {
      if (value == null || !Number.isFinite(value)) return DASH;
      if (hidden) return HIDDEN_AMOUNT;
      const text = amounts.formatRoundedAmount(value, currency);
      return options?.signed && Math.round(value) > 0 ? `+${text}` : text;
    },
    [amounts, hidden],
  );
  const compact = useCallback<ReportFormat["compact"]>(
    (value, currency) => (hidden ? HIDDEN_AMOUNT : amounts.formatCompactAmount(value, currency)),
    [amounts, hidden],
  );
  const percent = useCallback<ReportFormat["percent"]>(
    (ratio, options) =>
      ratio == null || !Number.isFinite(ratio)
        ? DASH
        : numbers.formatPercent(ratio, {
            digits: options?.digits ?? 1,
            signDisplay: options?.signed ? "exceptZero" : "auto",
          }),
    [numbers],
  );
  const decimal = useCallback(
    (value: number) =>
      numbers.formatDecimal(value, { minimumFractionDigits: 1, maximumFractionDigits: 1 }),
    [numbers],
  );
  const date = useCallback(
    (iso: string) =>
      dates.formatCalendarDate(iso.slice(0, 10), {
        day: "2-digit",
        month: "2-digit",
        year: "numeric",
      }),
    [dates],
  );
  const dayMonth = useCallback(
    (iso: string) =>
      dates.formatCalendarDate(iso.slice(0, 10), { day: "2-digit", month: "2-digit" }),
    [dates],
  );
  const longDate = useCallback(
    (iso: string) =>
      dates.formatCalendarDate(iso.slice(0, 10), {
        day: "numeric",
        month: "long",
        year: "numeric",
      }),
    [dates],
  );
  const shortMonth = useCallback(
    (month: string) => dates.formatCalendarDate(`${month}-01`, { month: "short" }),
    [dates],
  );
  const longMonth = useCallback(
    (month: string) => dates.formatCalendarDate(`${month}-01`, { month: "long", year: "numeric" }),
    [dates],
  );

  return useMemo(
    () => ({
      hidden,
      money,
      compact,
      percent,
      decimal,
      date,
      dayMonth,
      longDate,
      shortMonth,
      longMonth,
    }),
    [hidden, money, compact, percent, decimal, date, dayMonth, longDate, shortMonth, longMonth],
  );
}
