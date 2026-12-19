import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Bar, BarChart, ReferenceLine, Tooltip, XAxis, YAxis } from "recharts";

import { DashboardCard } from "@/components/dashboard-card";
import { cn } from "@/lib/utils";
import { ChartContainer, type ChartConfig } from "@wealthfolio/ui/components/ui/chart";

import { useMonthLabel } from "../hooks/use-month-label";
import { LEVEL_COLORS } from "../lib/levels";
import { transferMonths, transferPairs, type TransferMonth } from "../lib/transfers";
import type { TreasuryCounterpart, TreasuryMonth, TreasuryTransfer } from "../types";
import { ChartTooltipBox, ChartTooltipRow, ChartTooltipTitle } from "./chart-tooltip";
import { SignedAmount } from "./signed-amount";

const INVESTMENTS_COLOR = "#5B7DA8";
const BACK_COLOR = "var(--muted-foreground)";

const SERIES = [
  { key: "toSavings", color: LEVEL_COLORS.savings },
  { key: "toLocked", color: LEVEL_COLORS.locked },
  { key: "toInvestments", color: INVESTMENTS_COLOR },
  { key: "back", color: BACK_COLOR },
] as const;
type SeriesKey = (typeof SERIES)[number]["key"];

interface TransfersCardProps {
  transfers: TreasuryTransfer[];
  accounts: TreasuryCounterpart[];
  months: TreasuryMonth[];
  currency: string;
}

/**
 * Money moved between the user's own accounts: each month, what left the everyday accounts
 * for savings, locked savings and investments, and what came back; then every pair of
 * accounts over the period.
 */
export function TransfersCard({ transfers, accounts, months, currency }: TransfersCardProps) {
  const { t } = useTranslation();
  const monthLabel = useMonthLabel();
  const [hovered, setHovered] = useState<SeriesKey | null>(null);
  const rows = useMemo(
    () =>
      transferMonths(
        transfers,
        accounts,
        months.map((month) => month.month),
      ),
    [transfers, accounts, months],
  );
  const pairs = useMemo(() => transferPairs(transfers), [transfers]);
  const names = useMemo(
    () => new Map(accounts.map((account) => [account.id, account.name])),
    [accounts],
  );
  const totals = rows.reduce(
    (sum, row) => ({
      toSavings: sum.toSavings + row.toSavings,
      toLocked: sum.toLocked + row.toLocked,
      toInvestments: sum.toInvestments + row.toInvestments,
      back: sum.back + row.back,
    }),
    { toSavings: 0, toLocked: 0, toInvestments: 0, back: 0 },
  );
  const shown = SERIES.filter((series) => totals[series.key] !== 0);
  const chartConfig = Object.fromEntries(
    SERIES.map((series) => [
      series.key,
      { label: t(`treasury:transfers.series.${series.key}`), color: series.color },
    ]),
  ) satisfies ChartConfig;

  return (
    <DashboardCard title={t("treasury:transfers.title")}>
      {transfers.length === 0 ? (
        <p className="text-muted-foreground py-4 text-sm">{t("treasury:transfers.empty")}</p>
      ) : (
        <div className="@container" data-testid="treasury-transfers">
          <div className="grid gap-5 @min-[46rem]:grid-cols-2 @min-[46rem]:gap-8">
            <div className="min-w-0 space-y-4">
              <div className="flex flex-wrap gap-x-4 gap-y-1">
                {shown.map((series) => (
                  <div
                    key={series.key}
                    className={cn(
                      "rounded-md px-2 py-1.5 transition-colors",
                      hovered === series.key ? "bg-muted/70" : "hover:bg-muted/50",
                    )}
                    onMouseEnter={() => setHovered(series.key)}
                    onMouseLeave={() => setHovered(null)}
                  >
                    <div className="text-muted-foreground flex items-center gap-1.5 text-xs whitespace-nowrap">
                      <span
                        aria-hidden
                        className="size-2 rounded-full"
                        style={{ backgroundColor: series.color }}
                      />
                      {t(`treasury:transfers.series.${series.key}`)}
                    </div>
                    <SignedAmount
                      value={Math.abs(totals[series.key])}
                      currency={currency}
                      showPlus={false}
                      className="text-base font-medium"
                    />
                  </div>
                ))}
              </div>

              {rows.length > 1 && shown.length > 0 && (
                <ChartContainer config={chartConfig} className="h-44 w-full" data-no-swipe-drag>
                  <BarChart
                    data={rows}
                    stackOffset="sign"
                    margin={{ top: 4, right: 8, left: 8, bottom: 0 }}
                    onMouseLeave={() => setHovered(null)}
                  >
                    <XAxis
                      dataKey="month"
                      axisLine={false}
                      tickLine={false}
                      interval="preserveStartEnd"
                      minTickGap={12}
                      height={18}
                      tick={{ fill: "var(--muted-foreground)", fontSize: "0.6875rem" }}
                      tickFormatter={(month: string) => monthLabel(month)}
                    />
                    <YAxis hide />
                    <ReferenceLine y={0} stroke="var(--border)" />
                    <Tooltip
                      cursor={{ fill: "var(--muted)", fillOpacity: 0.4 }}
                      isAnimationActive={false}
                      content={({ active, payload }) => {
                        const row = payload?.[0]?.payload as TransferMonth | undefined;
                        if (!active || !row) return null;
                        return (
                          <ChartTooltipBox>
                            <ChartTooltipTitle>{monthLabel(row.month, true)}</ChartTooltipTitle>
                            {shown.map((series) => (
                              <ChartTooltipRow
                                key={series.key}
                                color={series.color}
                                label={t(`treasury:transfers.series.${series.key}`)}
                                value={
                                  <SignedAmount
                                    value={Math.abs(row[series.key])}
                                    currency={currency}
                                    showPlus={false}
                                  />
                                }
                              />
                            ))}
                          </ChartTooltipBox>
                        );
                      }}
                    />
                    {shown.map((series) => (
                      <Bar
                        key={series.key}
                        dataKey={series.key}
                        stackId="transfers"
                        fill={series.color}
                        fillOpacity={hovered !== null && hovered !== series.key ? 0.25 : 0.85}
                        isAnimationActive={false}
                        onMouseEnter={() => setHovered(series.key)}
                      />
                    ))}
                  </BarChart>
                </ChartContainer>
              )}
            </div>
            <div className="min-w-0 space-y-3">
              <div>
                <div className="mb-1 text-sm font-medium">{t("treasury:transfers.pairs")}</div>
                <ul className="divide-border/60 divide-y text-sm">
                  {pairs.map((pair) => (
                    <li
                      key={`${pair.fromAccountId}-${pair.toAccountId}`}
                      className="hover:bg-muted/40 -mx-2 flex items-baseline gap-2 rounded-md px-2 py-1.5 transition-colors"
                    >
                      <span className="min-w-0 flex-1 break-words">
                        {names.get(pair.fromAccountId) ?? pair.fromAccountId}
                        <span className="text-muted-foreground"> → </span>
                        {names.get(pair.toAccountId) ?? pair.toAccountId}
                      </span>
                      <span className="text-muted-foreground shrink-0 text-xs">
                        {t("treasury:transfers.count", { count: pair.count })}
                      </span>
                      <SignedAmount value={pair.amount} currency={currency} showPlus={false} />
                    </li>
                  ))}
                </ul>
              </div>
              <p className="text-muted-foreground text-xs leading-snug">
                {t("treasury:transfers.hint")}
              </p>
            </div>
          </div>
        </div>
      )}
    </DashboardCard>
  );
}
