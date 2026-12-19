import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  Area,
  Bar,
  BarChart,
  Cell,
  ComposedChart,
  Line,
  ReferenceLine,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";

import { DashboardCard } from "@/components/dashboard-card";
import { AmountInput } from "@/features/spending/components/amount-input";
import { SPENDING_THEME, tint } from "@/features/spending/lib/theme";
import { cn } from "@/lib/utils";
import { useDateFormatting } from "@wealthfolio/ui";
import { ChartContainer, type ChartConfig } from "@wealthfolio/ui/components/ui/chart";

import { useMonthLabel } from "../hooks/use-month-label";
import { useTreasurySettings, useUpdateTreasurySettings } from "../hooks/use-treasury-settings";
import { everydayBalances, isEverydayLevel } from "../lib/levels";
import {
  monthLowPoints,
  typicalMonth,
  type DayProfilePoint,
  type MonthLowPoint,
} from "../lib/low-points";
import type { TreasuryAccount, TreasuryDailyBalance } from "../types";
import { ChartTooltipBox, ChartTooltipRow, ChartTooltipTitle } from "./chart-tooltip";
import { SignedAmount } from "./signed-amount";

interface LowPointsCardProps {
  accounts: TreasuryAccount[];
  days: TreasuryDailyBalance[];
  currency: string;
}

/**
 * How low the everyday money (current accounts, less what the cards owe) gets: each month's
 * lowest balance, its days under zero or under the user's threshold, and how the balance
 * moves through a typical month.
 */
export function LowPointsCard({ accounts, days, currency }: LowPointsCardProps) {
  const { t } = useTranslation();
  const dateFormatting = useDateFormatting();
  const monthLabel = useMonthLabel();
  const { settings } = useTreasurySettings();
  const updateSettings = useUpdateTreasurySettings();
  const threshold = settings.lowBalanceThreshold;
  const [hoveredMonth, setHoveredMonth] = useState<string | null>(null);

  const dates = useMemo(() => days.map((day) => day.date), [days]);
  const balances = useMemo(() => everydayBalances(accounts, days.length), [accounts, days.length]);
  const months = useMemo(
    () => monthLowPoints(dates, balances, threshold),
    [dates, balances, threshold],
  );
  const profile = useMemo(() => typicalMonth(dates, balances), [dates, balances]);
  const everydayOnly = accounts.some((account) => isEverydayLevel(account.level));
  const daysBelowZero = months.reduce((sum, month) => sum + month.daysBelowZero, 0);
  const daysBelowThreshold = months.reduce((sum, month) => sum + month.daysBelowThreshold, 0);
  const lowest = months.reduce<MonthLowPoint | null>(
    (low, month) => (low === null || month.lowest < low.lowest ? month : low),
    null,
  );
  const formatDay = (date: string) =>
    dateFormatting.formatCalendarDate(date, { day: "numeric", month: "short", year: "numeric" });

  const barConfig = { lowest: { label: t("treasury:lowPoints.lowest") } } satisfies ChartConfig;
  const profileConfig = {
    average: { label: t("treasury:lowPoints.profile.average") },
  } satisfies ChartConfig;

  return (
    <DashboardCard title={t("treasury:lowPoints.title")}>
      <div className="@container" data-testid="treasury-low-points">
        <div className="grid gap-5 @min-[46rem]:grid-cols-2 @min-[46rem]:gap-8">
          <div className="min-w-0 space-y-4">
            <p className="text-muted-foreground text-xs leading-snug">
              {everydayOnly ? t("treasury:lowPoints.scope") : t("treasury:lowPoints.scopeAll")}
            </p>

            <div className="flex flex-wrap gap-x-8 gap-y-3">
              <Stat label={t("treasury:lowPoints.lowestOfPeriod")}>
                {lowest ? (
                  <>
                    <SignedAmount value={lowest.lowest} currency={currency} showPlus={false} />
                    <span className="text-muted-foreground block text-xs font-normal">
                      {formatDay(lowest.lowestDate)}
                    </span>
                  </>
                ) : (
                  "—"
                )}
              </Stat>
              <Stat label={t("treasury:lowPoints.daysBelowZero")}>
                <span
                  className={cn(daysBelowZero > 0 && "text-destructive")}
                  data-testid="treasury-days-below-zero"
                >
                  {t("treasury:lowPoints.days", { count: daysBelowZero })}
                </span>
              </Stat>
              <Stat label={t("treasury:lowPoints.threshold")}>
                <div className="flex items-center gap-2">
                  <div className="w-28">
                    <AmountInput
                      value={threshold ?? 0}
                      onCommit={(value) => {
                        const next = Number(value);
                        updateSettings.mutate({
                          lowBalanceThreshold: Number.isFinite(next) && next !== 0 ? next : null,
                        });
                      }}
                      variant={threshold === null ? "dashed" : "default"}
                    />
                  </div>
                  {threshold !== null && (
                    <span
                      className="text-xs font-normal"
                      data-testid="treasury-days-below-threshold"
                    >
                      {t("treasury:lowPoints.days", { count: daysBelowThreshold })}
                    </span>
                  )}
                </div>
              </Stat>
            </div>

            {months.length > 1 && (
              <ChartContainer config={barConfig} className="h-36 w-full" data-no-swipe-drag>
                <BarChart
                  data={months}
                  margin={{ top: 4, right: 8, left: 8, bottom: 0 }}
                  onMouseLeave={() => setHoveredMonth(null)}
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
                  {threshold !== null && (
                    <ReferenceLine y={threshold} stroke="var(--warning)" strokeDasharray="3 3" />
                  )}
                  <Tooltip
                    cursor={{ fill: "var(--muted)", fillOpacity: 0.4 }}
                    isAnimationActive={false}
                    content={({ active, payload }) => {
                      const month = payload?.[0]?.payload as MonthLowPoint | undefined;
                      if (!active || !month) return null;
                      return (
                        <ChartTooltipBox>
                          <ChartTooltipTitle>{monthLabel(month.month, true)}</ChartTooltipTitle>
                          <ChartTooltipRow
                            strong
                            label={t("treasury:lowPoints.lowest")}
                            value={
                              <SignedAmount
                                value={month.lowest}
                                currency={currency}
                                showPlus={false}
                              />
                            }
                          />
                          <ChartTooltipRow
                            label={t("treasury:lowPoints.on")}
                            value={formatDay(month.lowestDate)}
                          />
                          <ChartTooltipRow
                            label={t("treasury:lowPoints.daysBelowZero")}
                            value={t("treasury:lowPoints.days", { count: month.daysBelowZero })}
                          />
                          {threshold !== null && (
                            <ChartTooltipRow
                              label={t("treasury:lowPoints.daysBelowThreshold")}
                              value={t("treasury:lowPoints.days", {
                                count: month.daysBelowThreshold,
                              })}
                            />
                          )}
                        </ChartTooltipBox>
                      );
                    }}
                  />
                  <Bar
                    dataKey="lowest"
                    radius={3}
                    isAnimationActive={false}
                    onMouseEnter={(_, index) => setHoveredMonth(months[index]?.month ?? null)}
                  >
                    {months.map((month) => (
                      <Cell
                        key={month.month}
                        fill={
                          month.lowest < 0
                            ? "var(--destructive)"
                            : threshold !== null && month.lowest < threshold
                              ? "var(--warning)"
                              : SPENDING_THEME.deep
                        }
                        fillOpacity={
                          hoveredMonth !== null && hoveredMonth !== month.month ? 0.35 : 0.85
                        }
                      />
                    ))}
                  </Bar>
                </BarChart>
              </ChartContainer>
            )}
          </div>
          <div className="min-w-0 space-y-2">
            <div className="text-sm font-medium">{t("treasury:lowPoints.profile.title")}</div>
            {profile.months < 2 || profile.points.length < 28 ? (
              <p className="text-muted-foreground text-xs">
                {t("treasury:lowPoints.profile.tooShort")}
              </p>
            ) : (
              <>
                <p
                  className="text-muted-foreground text-xs leading-snug"
                  data-testid="treasury-profile-summary"
                >
                  {t("treasury:lowPoints.profile.summary", {
                    count: profile.months,
                    deepest: profile.deepestDay,
                    highest: profile.highestDay,
                  })}
                </p>
                <ChartContainer config={profileConfig} className="h-44 w-full" data-no-swipe-drag>
                  <ComposedChart
                    data={profile.points}
                    margin={{ top: 4, right: 8, left: 8, bottom: 0 }}
                  >
                    <XAxis
                      dataKey="day"
                      axisLine={false}
                      tickLine={false}
                      ticks={[1, 5, 10, 15, 20, 25, 31]}
                      height={18}
                      tick={{ fill: "var(--muted-foreground)", fontSize: "0.6875rem" }}
                    />
                    <YAxis hide />
                    <ReferenceLine y={0} stroke="var(--border)" />
                    <Tooltip
                      cursor={{ stroke: "var(--muted-foreground)", strokeOpacity: 0.35 }}
                      isAnimationActive={false}
                      content={({ active, payload }) => {
                        const point = payload?.[0]?.payload as DayProfilePoint | undefined;
                        if (!active || !point) return null;
                        return (
                          <ChartTooltipBox>
                            <ChartTooltipTitle>
                              {t("treasury:lowPoints.profile.day", { day: point.day })}
                            </ChartTooltipTitle>
                            <ChartTooltipRow
                              strong
                              label={t("treasury:lowPoints.profile.average")}
                              value={<SignedAmount value={point.average} currency={currency} />}
                            />
                            <ChartTooltipRow
                              label={t("treasury:lowPoints.profile.range")}
                              value={
                                <>
                                  <SignedAmount value={point.low} currency={currency} />
                                  {" … "}
                                  <SignedAmount value={point.high} currency={currency} />
                                </>
                              }
                            />
                            <ChartTooltipRow
                              label={t("treasury:lowPoints.profile.months")}
                              value={point.months}
                            />
                          </ChartTooltipBox>
                        );
                      }}
                    />
                    <Area
                      dataKey={(point: DayProfilePoint) => [point.low, point.high]}
                      stroke="none"
                      fill={tint(SPENDING_THEME.deep, 0.15)}
                      isAnimationActive={false}
                      activeDot={false}
                    />
                    <Line
                      type="monotone"
                      dataKey="average"
                      stroke={SPENDING_THEME.deep}
                      strokeWidth={1.75}
                      dot={false}
                      activeDot={{ r: 4, strokeWidth: 2, stroke: "var(--background)" }}
                      isAnimationActive={false}
                    />
                  </ComposedChart>
                </ChartContainer>
                <p className="text-muted-foreground text-xs leading-snug">
                  {t("treasury:lowPoints.profile.hint")}
                </p>
              </>
            )}
          </div>
        </div>
      </div>
    </DashboardCard>
  );
}

function Stat({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="min-w-0">
      <div className="text-muted-foreground text-xs">{label}</div>
      <div className="text-base font-medium">{children}</div>
    </div>
  );
}
