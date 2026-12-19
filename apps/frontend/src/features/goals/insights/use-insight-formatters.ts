import { useBalancePrivacy } from "@/hooks/use-balance-privacy";
import { useDateFormatting, useNumberFormatting } from "@wealthfolio/ui";
import { useMemo } from "react";
import type { InsightFormatters } from "./insight-text";

export const HIDDEN_AMOUNT = "••••";

/** Amounts in `currency` (masked while balances are hidden), percents and months. */
export function useInsightFormatters(currency: string): InsightFormatters {
  const numberFormatting = useNumberFormatting();
  const dateFormatting = useDateFormatting();
  const { isBalanceHidden } = useBalancePrivacy();
  return useMemo(
    () => ({
      // Whole units: the texts speak of « 334 € par mois », not « 333,33 € ».
      amount: (value: number) =>
        isBalanceHidden
          ? HIDDEN_AMOUNT
          : numberFormatting.formatDecimal(Math.round(value), {
              style: "currency",
              currency,
              minimumFractionDigits: 0,
              maximumFractionDigits: 0,
            }),
      percent: (value: number, digits = 1) => numberFormatting.formatPercent(value, { digits }),
      number: (value: number) =>
        numberFormatting.formatDecimal(value, { maximumFractionDigits: 1 }),
      month: (isoDate: string) =>
        dateFormatting.formatCalendarDate(isoDate.slice(0, 10), {
          month: "long",
          year: "numeric",
        }),
    }),
    [currency, dateFormatting, isBalanceHidden, numberFormatting],
  );
}
