import { useTranslation } from "react-i18next";
import { Link } from "react-router-dom";

import { addCalendarDays, localDateParts } from "@/features/spending/lib/timezone";
import { SPENDING_THEME } from "@/features/spending/lib/theme";
import { cn, parseLocalDate } from "@/lib/utils";
import { Icons, useDateFormatting } from "@wealthfolio/ui";

import {
  isNoticeableUnexplained,
  reconciliationLines,
  type ReconciliationKey,
  type ReconciliationLine,
} from "../lib/reconciliation";
import type { TreasuryFlows } from "../types";
import { SignedAmount } from "./signed-amount";

// The Spending tab's colours for its own figures (CashFlowStrip), neutral ones for the rest.
const LINE_COLORS: Record<ReconciliationKey, string> = {
  income: "var(--success)",
  spending: SPENDING_THEME.deep,
  excludedSpending: "color-mix(in oklab, var(--muted-foreground) 45%, transparent)",
  saved: "#6B8E54",
  fromSavings: "#6B8E54",
  internalTransfers: "var(--chart-1)",
  other: "color-mix(in oklab, var(--muted-foreground) 75%, transparent)",
  pending: "color-mix(in oklab, var(--muted-foreground) 45%, transparent)",
  unexplained: "var(--status-warn)",
};

// Lines whose meaning is not obvious carry a one-line explanation.
const EXPLAINED: ReadonlySet<ReconciliationKey> = new Set([
  "spending",
  "excludedSpending",
  "internalTransfers",
  "other",
  "pending",
  "unexplained",
]);

interface ReconciliationListProps {
  flows: TreasuryFlows;
  openingBalance: number;
  closingBalance: number;
  /** YYYY-MM-DD: the opening balance is the one at the end of the day before. */
  startDate: string;
  endDate: string;
  currency: string;
  /** The transactions view listing a line's activities. */
  hrefFor: (line: ReconciliationLine) => string;
  /**
   * Explain the less obvious lines; off where the period's card already does,
   * except for a difference worth a look.
   */
  showHints?: boolean;
  className?: string;
}

/** From the opening balance to the closing one, one line per kind of movement. */
export function ReconciliationList({
  flows,
  openingBalance,
  closingBalance,
  startDate,
  endDate,
  currency,
  hrefFor,
  showHints = true,
  className,
}: ReconciliationListProps) {
  const { t } = useTranslation();
  const dateFormatting = useDateFormatting();
  const dayLabel = (date: string) =>
    dateFormatting.formatCalendarDate(date, { day: "numeric", month: "short", year: "numeric" });
  const openingDay = addCalendarDays(localDateParts(parseLocalDate(startDate)), -1);
  const lines = reconciliationLines(flows);

  return (
    <div className={cn("text-sm", className)} data-testid="treasury-reconciliation">
      <BalanceRow
        label={t("treasury:lines.opening", { date: dayLabel(formatParts(openingDay)) })}
        value={openingBalance}
        currency={currency}
      />
      <ul className="my-1 space-y-px">
        {lines.map((line) => {
          const warn = line.key === "unexplained" && isNoticeableUnexplained(line.amount);
          return (
            <li key={line.key}>
              <Link
                to={hrefFor(line)}
                className={cn(
                  "group -mx-2 flex items-start justify-between gap-3 rounded-md px-2 py-1.5 transition-colors",
                  warn ? "bg-warning-subtle/60 hover:bg-warning-subtle" : "hover:bg-muted/60",
                )}
                data-testid={`treasury-line-${line.key}`}
              >
                <span className="flex min-w-0 items-start gap-2">
                  <span
                    aria-hidden
                    className="mt-1.5 size-2 shrink-0 rounded-full"
                    style={{ backgroundColor: LINE_COLORS[line.key] }}
                  />
                  <span className="min-w-0">
                    <span className={cn("block", warn && "text-foreground font-medium")}>
                      {t(`treasury:lines.${line.key}`)}
                    </span>
                    {(showHints || warn) && EXPLAINED.has(line.key) && (
                      <span className="text-muted-foreground block text-xs leading-snug">
                        {t(`treasury:hints.${line.key}`)}
                      </span>
                    )}
                  </span>
                </span>
                <span className="flex shrink-0 items-center gap-1">
                  <SignedAmount
                    value={line.amount}
                    currency={currency}
                    className={cn(warn && "text-warning-subtle-foreground font-medium")}
                  />
                  <Icons.ChevronRight
                    aria-hidden
                    className="text-muted-foreground/0 group-hover:text-muted-foreground size-3.5 transition-colors rtl:rotate-180"
                  />
                </span>
              </Link>
            </li>
          );
        })}
      </ul>
      <BalanceRow
        label={t("treasury:lines.closing", { date: dayLabel(endDate) })}
        value={closingBalance}
        currency={currency}
        className="border-border/60 border-t pt-2"
      />
    </div>
  );
}

function BalanceRow({
  label,
  value,
  currency,
  className,
}: {
  label: string;
  value: number;
  currency: string;
  className?: string;
}) {
  return (
    <div className={cn("flex items-baseline justify-between gap-3 py-1 font-medium", className)}>
      <span>{label}</span>
      <SignedAmount value={value} currency={currency} showPlus={false} className="me-[1.125rem]" />
    </div>
  );
}

function formatParts({ year, month, day }: { year: number; month: number; day: number }) {
  return `${year}-${String(month).padStart(2, "0")}-${String(day).padStart(2, "0")}`;
}
