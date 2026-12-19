import { useMemo } from "react";

import { useBalancePrivacy } from "@/hooks/use-balance-privacy";
import { useAmountFormatting, useDateFormatting, useNumberFormatting } from "@wealthfolio/ui";

import type { AlertFormatters } from "../lib/alert-text";

const HIDDEN = "••••";

/** The alerts' figures in the user's locale; amounts follow the balance privacy. */
export function useAlertFormatters(): AlertFormatters {
  const amounts = useAmountFormatting();
  const numbers = useNumberFormatting();
  const dates = useDateFormatting();
  const { isBalanceHidden } = useBalancePrivacy();
  return useMemo(() => {
    const thisYear = new Date().getFullYear();
    return {
      amount: (value, currency) =>
        isBalanceHidden ? HIDDEN : amounts.formatAmount(value, currency),
      // Zero says nothing about the balances; a threshold the user chose does.
      roundAmount: (value, currency) =>
        isBalanceHidden && value !== 0 ? HIDDEN : amounts.formatRoundedAmount(value, currency),
      percent: (fraction) => numbers.formatPercent(fraction, { digits: 0 }),
      ratio: (value) =>
        numbers.formatDecimal(value, { minimumFractionDigits: 1, maximumFractionDigits: 1 }),
      date: (day) =>
        dates.formatCalendarDate(
          day,
          Number(day.slice(0, 4)) === thisYear
            ? { day: "numeric", month: "long" }
            : { day: "numeric", month: "long", year: "numeric" },
        ),
      month: (month) => dates.formatCalendarDate(`${month}-01`, { month: "long", year: "numeric" }),
    };
  }, [amounts, numbers, dates, isBalanceHidden]);
}
