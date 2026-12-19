import { useBalancePrivacy } from "@/hooks/use-balance-privacy";
import { cn } from "@/lib/utils";
import { useAmountFormatting } from "@wealthfolio/ui";

import { isNegligible } from "../lib/reconciliation";

interface SignedAmountProps {
  value: number;
  currency: string;
  /** Prefix positive amounts with "+" (negative ones always carry "−"). */
  showPlus?: boolean;
  /** Green when positive, red when negative. */
  colored?: boolean;
  /** Compact notation (1,2 k€), for narrow columns. */
  compact?: boolean;
  className?: string;
}

/** An amount with its currency and sign, hidden with the balances. */
export function SignedAmount({
  value,
  currency,
  showPlus = true,
  colored = false,
  compact = false,
  className,
}: SignedAmountProps) {
  const formatting = useAmountFormatting();
  const { isBalanceHidden } = useBalancePrivacy();
  const zero = isNegligible(value);
  const sign = zero ? "" : value < 0 ? "−" : showPlus ? "+" : "";
  const magnitude = zero ? 0 : Math.abs(value);
  const text = compact
    ? formatting.formatCompactAmount(magnitude, currency)
    : formatting.formatAmount(magnitude, currency);
  return (
    <span
      className={cn(
        "tabular-nums whitespace-nowrap",
        colored && !zero && (value > 0 ? "text-success" : "text-destructive"),
        className,
      )}
    >
      {isBalanceHidden ? "••••" : `${sign}${text}`}
    </span>
  );
}
