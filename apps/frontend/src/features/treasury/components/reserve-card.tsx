import { useTranslation } from "react-i18next";
import { Line, LineChart, Tooltip, XAxis, YAxis } from "recharts";

import { DashboardCard } from "@/components/dashboard-card";
import { SPENDING_THEME } from "@/features/spending/lib/theme";
import { ChartContainer, type ChartConfig } from "@wealthfolio/ui/components/ui/chart";

import { useMonthLabel } from "../hooks/use-month-label";
import { useMonthsFormat } from "../hooks/use-months-format";
import type { TreasuryReserve, TreasuryReservePoint } from "../types";
import { ChartTooltipBox, ChartTooltipRow, ChartTooltipTitle } from "./chart-tooltip";
import { SignedAmount } from "./signed-amount";

/** How many months of spending the cash covers, how the average is taken, and its course. */
export function ReserveCard({ reserve, currency }: { reserve: TreasuryReserve; currency: string }) {
  const { t } = useTranslation();
  const monthLabel = useMonthLabel();
  const formatMonths = useMonthsFormat();
  const points = reserve.history.filter((point) => point.monthsCovered !== null);
  const chartConfig = {
    monthsCovered: { label: t("treasury:reserve.title") },
  } satisfies ChartConfig;

  return (
    <DashboardCard title={t("treasury:reserve.title")} stretch>
      {reserve.monthsCovered === null ? (
        <p className="text-muted-foreground py-4 text-sm" data-testid="treasury-reserve-empty">
          {t("treasury:reserve.noAverage")}
        </p>
      ) : (
        <div className="flex flex-1 flex-col gap-3" data-testid="treasury-reserve">
          <div>
            <div className="text-3xl font-light tabular-nums">
              {t("treasury:reserve.value", { months: formatMonths(reserve.monthsCovered) })}
            </div>
            <p className="text-muted-foreground mt-1 text-xs leading-snug">
              {t("treasury:reserve.explainPrefix")}{" "}
              <SignedAmount value={reserve.cash} currency={currency} showPlus={false} />{" "}
              {t("treasury:reserve.explainMiddle")}{" "}
              <SignedAmount
                value={reserve.averageMonthlySpending}
                currency={currency}
                showPlus={false}
              />{" "}
              {t("treasury:reserve.explainSuffix", {
                from: reserve.averageFrom ? monthLabel(reserve.averageFrom, true) : "",
                to: reserve.averageTo ? monthLabel(reserve.averageTo, true) : "",
              })}
            </p>
          </div>
          {points.length > 1 && (
            // Beside the reconciliation, the course takes the height the pair leaves.
            <ChartContainer
              config={chartConfig}
              className="aspect-auto min-h-28 w-full flex-1"
              data-no-swipe-drag
            >
              <LineChart data={points} margin={{ top: 6, right: 8, left: 8, bottom: 0 }}>
                <XAxis
                  dataKey="month"
                  axisLine={false}
                  tickLine={false}
                  interval="preserveStartEnd"
                  minTickGap={16}
                  height={18}
                  tick={{ fill: "var(--muted-foreground)", fontSize: "0.6875rem" }}
                  tickFormatter={(month: string) => monthLabel(month)}
                />
                <YAxis hide domain={["dataMin - 0.5", "dataMax + 0.5"]} />
                <Tooltip
                  cursor={{ stroke: "var(--muted-foreground)", strokeOpacity: 0.35 }}
                  isAnimationActive={false}
                  content={({ active, payload }) => {
                    const point = payload?.[0]?.payload as TreasuryReservePoint | undefined;
                    if (!active || !point || point.monthsCovered === null) return null;
                    return (
                      <ChartTooltipBox>
                        <ChartTooltipTitle>{monthLabel(point.month, true)}</ChartTooltipTitle>
                        <ChartTooltipRow
                          strong
                          label={t("treasury:reserve.title")}
                          value={t("treasury:reserve.months", {
                            months: formatMonths(point.monthsCovered),
                          })}
                        />
                        <ChartTooltipRow
                          label={t("treasury:reserve.cash")}
                          value={
                            <SignedAmount value={point.cash} currency={currency} showPlus={false} />
                          }
                        />
                        <ChartTooltipRow
                          label={t("treasury:reserve.average")}
                          value={
                            <SignedAmount
                              value={point.averageMonthlySpending}
                              currency={currency}
                              showPlus={false}
                            />
                          }
                        />
                      </ChartTooltipBox>
                    );
                  }}
                />
                <Line
                  type="monotone"
                  dataKey="monthsCovered"
                  stroke={SPENDING_THEME.deep}
                  strokeWidth={1.75}
                  dot={{ r: 2, fill: SPENDING_THEME.deep, strokeWidth: 0 }}
                  activeDot={{ r: 4, strokeWidth: 2, stroke: "var(--background)" }}
                  isAnimationActive={false}
                />
              </LineChart>
            </ChartContainer>
          )}
        </div>
      )}
    </DashboardCard>
  );
}
