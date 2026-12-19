import { useId, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { Area, AreaChart, ReferenceLine, Tooltip, XAxis, YAxis } from "recharts";

import { SPENDING_THEME } from "@/features/spending/lib/theme";
import { useBalancePrivacy } from "@/hooks/use-balance-privacy";
import { useDateFormatting } from "@wealthfolio/ui";
import { ChartContainer, type ChartConfig } from "@wealthfolio/ui/components/ui/chart";

import type { TreasuryDailyBalance } from "../types";
import { SignedAmount } from "./signed-amount";

interface TreasuryBalanceChartProps {
  days: TreasuryDailyBalance[];
  openingBalance: number;
  currency: string;
  /** A click on the curve opens that day's month ("YYYY-MM"). */
  onSelectMonth?: (month: string) => void;
}

/** The retained accounts' balance at the end of each day, against the opening balance. */
export function TreasuryBalanceChart({
  days,
  openingBalance,
  currency,
  onSelectMonth,
}: TreasuryBalanceChartProps) {
  const { t } = useTranslation();
  const dateFormatting = useDateFormatting();
  const { isBalanceHidden } = useBalancePrivacy();
  const gradientId = `treasury-fill-${useId()}`;
  const color = SPENDING_THEME.deep;

  // One tick per month start, or a few days when the period sits in one month.
  const { ticks, spansMonths } = useMemo(() => {
    const monthStarts = days.filter((d, i) => i === 0 || d.date.endsWith("-01")).map((d) => d.date);
    if (monthStarts.length >= 2) return { ticks: monthStarts, spansMonths: true };
    const step = Math.max(1, Math.ceil(days.length / 6));
    return {
      ticks: days.filter((_, i) => i % step === 0).map((d) => d.date),
      spansMonths: false,
    };
  }, [days]);
  const spansYears = new Set(days.map((d) => d.date.slice(0, 4))).size > 1;

  const values = days.map((d) => d.balance);
  const low = Math.min(openingBalance, ...values);
  const high = Math.max(openingBalance, ...values);
  const padding = Math.max((high - low) * 0.08, Math.abs(high) * 0.01, 1);

  const chartConfig = {
    balance: { label: t("treasury:chart.balance") },
  } satisfies ChartConfig;

  return (
    <ChartContainer
      config={chartConfig}
      className="h-full w-full [&_.recharts-surface]:outline-none"
      data-no-swipe-drag
    >
      <AreaChart
        data={days}
        margin={{ top: 8, right: 24, left: 16, bottom: 0 }}
        onClick={(state) => {
          const date = state?.activeLabel;
          if (typeof date === "string" && onSelectMonth) onSelectMonth(date.slice(0, 7));
        }}
        style={{ cursor: onSelectMonth ? "pointer" : undefined }}
      >
        <defs>
          <linearGradient id={gradientId} x1="0" y1="0" x2="0" y2="1">
            <stop offset="5%" stopColor={color} stopOpacity={0.22} />
            <stop offset="70%" stopColor={color} stopOpacity={0.1} />
            <stop offset="100%" stopColor={color} stopOpacity={0} />
          </linearGradient>
        </defs>
        <XAxis
          dataKey="date"
          ticks={ticks}
          axisLine={false}
          tickLine={false}
          height={24}
          interval="preserveStartEnd"
          minTickGap={12}
          tick={{ fill: "var(--muted-foreground)", fontSize: "0.6875rem" }}
          tickFormatter={(date: string) =>
            spansMonths
              ? dateFormatting.formatCalendarDate(date, {
                  month: "short",
                  ...(spansYears ? { year: "2-digit" } : {}),
                })
              : dateFormatting.formatCalendarDate(date, { day: "numeric", month: "short" })
          }
        />
        <YAxis hide type="number" domain={[low - padding, high + padding]} />
        <ReferenceLine
          y={openingBalance}
          stroke="var(--muted-foreground)"
          strokeOpacity={0.45}
          strokeDasharray="3 3"
        />
        <Tooltip
          cursor={{ stroke: "var(--muted-foreground)", strokeOpacity: 0.35 }}
          isAnimationActive={false}
          offset={16}
          content={({ active, payload }) => {
            const day = payload?.[0]?.payload as TreasuryDailyBalance | undefined;
            if (!active || !day) return null;
            return (
              <div className="bg-background/95 rounded-md border px-2.5 py-1.5 text-xs shadow-sm backdrop-blur-sm">
                <div className="flex items-baseline justify-between gap-4">
                  <span className="text-muted-foreground">
                    {dateFormatting.formatCalendarDate(day.date, {
                      weekday: "short",
                      day: "numeric",
                      month: "short",
                      year: "numeric",
                    })}
                  </span>
                  <SignedAmount
                    value={day.balance}
                    currency={currency}
                    showPlus={false}
                    className="text-foreground font-semibold"
                  />
                </div>
                {!isBalanceHidden && (
                  <div className="text-muted-foreground flex items-baseline justify-between gap-4">
                    <span>{t("treasury:chart.sinceStart")}</span>
                    <SignedAmount
                      value={day.balance - openingBalance}
                      currency={currency}
                      colored
                    />
                  </div>
                )}
              </div>
            );
          }}
        />
        <Area
          type="monotone"
          dataKey="balance"
          stroke={color}
          strokeWidth={1.75}
          fill={`url(#${gradientId})`}
          fillOpacity={1}
          baseValue="dataMin"
          isAnimationActive={false}
          activeDot={{ r: 4, strokeWidth: 2, stroke: "var(--background)", fill: color }}
        />
      </AreaChart>
    </ChartContainer>
  );
}
