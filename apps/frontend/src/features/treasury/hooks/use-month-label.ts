import { useCallback } from "react";

import { useDateFormatting } from "@wealthfolio/ui";

/** "janv. 26" for "2026-01"; `long` gives "janvier 2026". */
export function useMonthLabel() {
  const dateFormatting = useDateFormatting();
  return useCallback(
    (month: string, long = false) =>
      dateFormatting.formatCalendarDate(
        `${month}-01`,
        long ? { month: "long", year: "numeric" } : { month: "short", year: "2-digit" },
      ),
    [dateFormatting],
  );
}
