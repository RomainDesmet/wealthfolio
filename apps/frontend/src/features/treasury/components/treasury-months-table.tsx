import { Fragment, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router-dom";

import { cn } from "@/lib/utils";
import { Icons, useDateFormatting } from "@wealthfolio/ui";

import {
  isNegligible,
  isNoticeableUnexplained,
  tableColumns,
  treasuryMonthRowId,
  type ReconciliationLine,
} from "../lib/reconciliation";
import type { TreasuryFlows, TreasuryMonth } from "../types";
import { ReconciliationList } from "./reconciliation-list";
import { SignedAmount } from "./signed-amount";

// Columns appear as the card widens: change and closing balance always, then the
// Spending figures, then the rest.
const MEDIUM = "hidden @min-[34rem]:table-cell";
const WIDE = "hidden @min-[50rem]:table-cell";

interface TreasuryMonthsTableProps {
  /** Oldest first, as the report gives them; shown newest first. */
  months: TreasuryMonth[];
  totals: TreasuryFlows;
  openingBalance: number;
  closingBalance: number;
  currency: string;
  expandedMonth: string | null;
  onToggleMonth: (month: string) => void;
  hrefFor: (line: ReconciliationLine, from: string, to: string) => string;
  monthHref: (from: string, to: string) => string;
}

export function TreasuryMonthsTable({
  months,
  totals,
  openingBalance,
  closingBalance,
  currency,
  expandedMonth,
  onToggleMonth,
  hrefFor,
  monthHref,
}: TreasuryMonthsTableProps) {
  const { t } = useTranslation();
  const dateFormatting = useDateFormatting();
  const multiYear = new Set(months.map((m) => m.month.slice(0, 4))).size > 1;
  const monthName = (month: string) => {
    const label = dateFormatting.formatCalendarDate(`${month}-01`, {
      month: "long",
      ...(multiYear || months.length === 1 ? { year: "numeric" } : {}),
    });
    return label.charAt(0).toLocaleUpperCase() + label.slice(1);
  };
  const totalColumns = tableColumns(totals);

  return (
    <div className="@container -mx-1 overflow-x-auto">
      <table className="w-full border-collapse text-sm" data-testid="treasury-months">
        <thead>
          <tr className="text-muted-foreground text-xs">
            <Th className="text-start">{t("treasury:months.month")}</Th>
            <Th className={MEDIUM}>{t("treasury:months.income")}</Th>
            <Th className={MEDIUM}>{t("treasury:months.spending")}</Th>
            <Th className={WIDE}>{t("treasury:months.saving")}</Th>
            <Th className={WIDE}>{t("treasury:months.other")}</Th>
            <Th className={WIDE}>{t("treasury:months.unexplained")}</Th>
            <Th>{t("treasury:months.change")}</Th>
            <Th>{t("treasury:months.closing")}</Th>
            <th aria-hidden className="w-5" />
          </tr>
        </thead>
        <tbody>
          {[...months].reverse().map((month) => {
            const columns = tableColumns(month.flows);
            const expanded = expandedMonth === month.month;
            const change = month.closingBalance - month.openingBalance;
            return (
              <Fragment key={month.month}>
                <tr
                  id={treasuryMonthRowId(month.month)}
                  className={cn(
                    "group border-border/50 cursor-pointer border-t transition-colors",
                    expanded ? "bg-muted/40" : "hover:bg-muted/40",
                  )}
                  onClick={() => onToggleMonth(month.month)}
                  data-testid="treasury-month-row"
                >
                  <td className="px-1 py-2 whitespace-nowrap">
                    <button
                      type="button"
                      className="text-start font-medium"
                      aria-expanded={expanded}
                      onClick={(event) => {
                        event.stopPropagation();
                        onToggleMonth(month.month);
                      }}
                    >
                      {monthName(month.month)}
                    </button>
                  </td>
                  <Td className={MEDIUM}>
                    <Cell value={columns.income} currency={currency} />
                  </Td>
                  <Td className={MEDIUM}>
                    <Cell value={columns.spending} currency={currency} />
                  </Td>
                  <Td className={WIDE}>
                    <Cell value={columns.saving} currency={currency} />
                  </Td>
                  <Td className={WIDE}>
                    <Cell value={columns.other} currency={currency} />
                  </Td>
                  <Td className={WIDE}>
                    <UnexplainedCell value={columns.unexplained} currency={currency} />
                  </Td>
                  <Td>
                    <SignedAmount
                      value={change}
                      currency={currency}
                      colored
                      className="font-medium"
                    />
                  </Td>
                  <Td>
                    <SignedAmount
                      value={month.closingBalance}
                      currency={currency}
                      showPlus={false}
                    />
                  </Td>
                  <td className="w-5 pe-1 text-end">
                    <Icons.ChevronDown
                      aria-hidden
                      className={cn(
                        "text-muted-foreground/60 group-hover:text-muted-foreground ms-auto size-4 transition-transform",
                        expanded && "rotate-180",
                      )}
                    />
                  </td>
                </tr>
                {expanded && (
                  <tr className="bg-muted/40">
                    <td colSpan={9} className="px-3 pt-1 pb-3">
                      <ReconciliationList
                        flows={month.flows}
                        openingBalance={month.openingBalance}
                        closingBalance={month.closingBalance}
                        startDate={month.startDate}
                        endDate={month.endDate}
                        currency={currency}
                        hrefFor={(line) => hrefFor(line, month.startDate, month.endDate)}
                        showHints={false}
                        className="max-w-xl"
                      />
                      <Link
                        to={monthHref(month.startDate, month.endDate)}
                        className="text-muted-foreground hover:text-foreground mt-2 inline-flex items-center gap-1 text-xs underline-offset-4 hover:underline"
                      >
                        {t("treasury:months.openMonth")}
                        <Icons.ArrowRight className="size-3 rtl:rotate-180" />
                      </Link>
                    </td>
                  </tr>
                )}
              </Fragment>
            );
          })}
        </tbody>
        {months.length > 1 && (
          <tfoot>
            <tr className="border-border border-t font-medium">
              <td className="px-1 py-2">{t("treasury:months.total")}</td>
              <Td className={MEDIUM}>
                <Cell value={totalColumns.income} currency={currency} />
              </Td>
              <Td className={MEDIUM}>
                <Cell value={totalColumns.spending} currency={currency} />
              </Td>
              <Td className={WIDE}>
                <Cell value={totalColumns.saving} currency={currency} />
              </Td>
              <Td className={WIDE}>
                <Cell value={totalColumns.other} currency={currency} />
              </Td>
              <Td className={WIDE}>
                <UnexplainedCell value={totalColumns.unexplained} currency={currency} />
              </Td>
              <Td>
                <SignedAmount
                  value={closingBalance - openingBalance}
                  currency={currency}
                  colored
                  className="font-medium"
                />
              </Td>
              <Td>
                <SignedAmount value={closingBalance} currency={currency} showPlus={false} />
              </Td>
              <td />
            </tr>
          </tfoot>
        )}
      </table>
    </div>
  );
}

function Th({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <th scope="col" className={cn("px-1 pb-1.5 text-end font-normal whitespace-nowrap", className)}>
      {children}
    </th>
  );
}

function Td({ children, className }: { children: ReactNode; className?: string }) {
  return <td className={cn("px-1 py-2 text-end", className)}>{children}</td>;
}

function Cell({ value, currency }: { value: number; currency: string }) {
  if (isNegligible(value)) return <span className="text-muted-foreground/50">—</span>;
  return <SignedAmount value={value} currency={currency} compact />;
}

function UnexplainedCell({ value, currency }: { value: number; currency: string }) {
  if (isNegligible(value)) return <span className="text-muted-foreground/50">—</span>;
  const warn = isNoticeableUnexplained(value);
  return (
    <span
      className={cn(
        "inline-flex items-center gap-1",
        warn && "text-warning-subtle-foreground font-medium",
      )}
    >
      {warn && <Icons.AlertCircle aria-hidden className="size-3.5" />}
      <SignedAmount value={value} currency={currency} compact />
    </span>
  );
}
