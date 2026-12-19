import { useCallback } from "react";

import { useNumberFormatting } from "@wealthfolio/ui";

/** "7,4" for 7.4 months, one decimal in the user's locale. */
export function useMonthsFormat() {
  const numbers = useNumberFormatting();
  return useCallback(
    (months: number) =>
      numbers.formatDecimal(months, { minimumFractionDigits: 1, maximumFractionDigits: 1 }),
    [numbers],
  );
}
