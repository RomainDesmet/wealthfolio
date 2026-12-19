import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Area, AreaChart, Tooltip, XAxis, YAxis } from "recharts";

import { DashboardCard } from "@/components/dashboard-card";
import { cn } from "@/lib/utils";
import { useDateFormatting } from "@wealthfolio/ui";
import { ChartContainer, type ChartConfig } from "@wealthfolio/ui/components/ui/chart";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@wealthfolio/ui/components/ui/select";

import { useUpdateTreasurySettings } from "../hooks/use-treasury-settings";
import { accountColors, LEVEL_COLORS, levelTotals, orderAccounts } from "../lib/levels";
import type { LiquidityLevel, TreasuryAccount, TreasuryDailyBalance } from "../types";
import { LIQUIDITY_LEVELS } from "../types";
import { ChartTooltipBox, ChartTooltipRow, ChartTooltipTitle } from "./chart-tooltip";
import { SignedAmount } from "./signed-amount";

const AUTOMATIC = "automatic";

interface LiquidityCardProps {
  accounts: TreasuryAccount[];
  days: TreasuryDailyBalance[];
  currency: string;
}

/**
 * Where the cash sits: one band per account, stacked, coloured by how readily it can be
 * spent (current accounts, savings, locked savings; cards below zero), and each account's
 * level, which the user can correct.
 */
export function LiquidityCard({ accounts, days, currency }: LiquidityCardProps) {
  const { t } = useTranslation();
  const dateFormatting = useDateFormatting();
  const updateSettings = useUpdateTreasurySettings();
  const [hovered, setHovered] = useState<{ account?: string; level?: LiquidityLevel } | null>(null);
  const ordered = useMemo(() => orderAccounts(accounts), [accounts]);
  const colors = useMemo(() => accountColors(accounts), [accounts]);
  const totals = levelTotals(accounts);
  const rows = useMemo(
    () =>
      days.map((day, i) => {
        const row: Record<string, number | string> = { date: day.date };
        for (const account of accounts) row[account.id] = account.balances[i] ?? 0;
        return row;
      }),
    [days, accounts],
  );
  // The levels that held money at some point of the period.
  const shownLevels = LIQUIDITY_LEVELS.filter((level) =>
    accounts.some(
      (account) => account.level === level && account.balances.some((balance) => balance !== 0),
    ),
  );
  const dimmed = (account: TreasuryAccount) =>
    hovered !== null &&
    (hovered.account ? hovered.account !== account.id : hovered.level !== account.level);
  const chartConfig = Object.fromEntries(
    accounts.map((account) => [account.id, { label: account.name, color: colors[account.id] }]),
  ) satisfies ChartConfig;

  return (
    <DashboardCard title={t("treasury:liquidity.title")}>
      <div className="@container" data-testid="treasury-liquidity">
        <div className="grid gap-5 @min-[46rem]:grid-cols-2 @min-[46rem]:gap-8">
          <div className="min-w-0 space-y-4">
            <div className="flex flex-wrap gap-x-4 gap-y-1">
              {shownLevels.map((level) => (
                <div
                  key={level}
                  className={cn(
                    "rounded-md px-2 py-1.5 transition-colors",
                    hovered?.level === level ? "bg-muted/70" : "hover:bg-muted/50",
                  )}
                  onMouseEnter={() => setHovered({ level })}
                  onMouseLeave={() => setHovered(null)}
                  data-testid={`treasury-level-${level}`}
                >
                  <div className="text-muted-foreground flex items-center gap-1.5 text-xs whitespace-nowrap">
                    <span
                      aria-hidden
                      className="size-2 rounded-full"
                      style={{ backgroundColor: LEVEL_COLORS[level] }}
                    />
                    {t(`treasury:levels.${level}`)}
                  </div>
                  <SignedAmount
                    value={totals[level]}
                    currency={currency}
                    showPlus={false}
                    className="text-base font-medium"
                  />
                </div>
              ))}
            </div>

            {days.length > 1 && (
              <ChartContainer config={chartConfig} className="h-64 w-full" data-no-swipe-drag>
                <AreaChart
                  data={rows}
                  stackOffset="sign"
                  margin={{ top: 4, right: 8, left: 8, bottom: 0 }}
                  onMouseLeave={() => setHovered(null)}
                >
                  <XAxis
                    dataKey="date"
                    axisLine={false}
                    tickLine={false}
                    interval="preserveStartEnd"
                    minTickGap={24}
                    height={18}
                    tick={{ fill: "var(--muted-foreground)", fontSize: "0.6875rem" }}
                    tickFormatter={(date: string) =>
                      dateFormatting.formatCalendarDate(date, { day: "numeric", month: "short" })
                    }
                  />
                  <YAxis hide />
                  <Tooltip
                    cursor={{ stroke: "var(--muted-foreground)", strokeOpacity: 0.35 }}
                    isAnimationActive={false}
                    content={({ active, payload }) => {
                      const row = payload?.[0]?.payload as
                        | Record<string, number | string>
                        | undefined;
                      if (!active || !row) return null;
                      const shown = ordered.filter((account) => Number(row[account.id]) !== 0);
                      const total = accounts.reduce((sum, a) => sum + Number(row[a.id] ?? 0), 0);
                      return (
                        <ChartTooltipBox>
                          <ChartTooltipTitle>
                            {dateFormatting.formatCalendarDate(String(row.date), {
                              day: "numeric",
                              month: "short",
                              year: "numeric",
                            })}
                          </ChartTooltipTitle>
                          {shown.map((account) => (
                            <ChartTooltipRow
                              key={account.id}
                              color={colors[account.id]}
                              label={account.name}
                              value={
                                <SignedAmount
                                  value={Number(row[account.id])}
                                  currency={currency}
                                  showPlus={false}
                                />
                              }
                            />
                          ))}
                          <ChartTooltipRow
                            strong
                            label={t("treasury:liquidity.total")}
                            value={
                              <SignedAmount value={total} currency={currency} showPlus={false} />
                            }
                          />
                        </ChartTooltipBox>
                      );
                    }}
                  />
                  {ordered.map((account) => (
                    <Area
                      key={account.id}
                      type="monotone"
                      dataKey={account.id}
                      stackId="cash"
                      stroke={colors[account.id]}
                      strokeWidth={1}
                      fill={colors[account.id]}
                      fillOpacity={dimmed(account) ? 0.12 : 0.55}
                      strokeOpacity={dimmed(account) ? 0.3 : 1}
                      isAnimationActive={false}
                      activeDot={false}
                      onMouseEnter={() => setHovered({ account: account.id })}
                    />
                  ))}
                </AreaChart>
              </ChartContainer>
            )}
            <p className="text-muted-foreground text-xs leading-snug">
              {t("treasury:liquidity.hint")}
            </p>
          </div>
          <div className="min-w-0 space-y-3">
            <ul className="divide-border/60 divide-y text-sm">
              {ordered.map((account) => (
                <li
                  key={account.id}
                  className={cn(
                    "-mx-2 flex items-start gap-3 rounded-md px-2 pt-1.5 pb-0.5 transition-colors",
                    hovered?.account === account.id ? "bg-muted/60" : "hover:bg-muted/40",
                  )}
                  onMouseEnter={() => setHovered({ account: account.id })}
                  onMouseLeave={() => setHovered(null)}
                >
                  <span
                    aria-hidden
                    className="mt-1.5 size-2.5 shrink-0 rounded-full"
                    style={{ backgroundColor: colors[account.id] }}
                  />
                  <div className="min-w-0 flex-1">
                    <div className="flex items-baseline justify-between gap-3">
                      <span className="min-w-0 truncate">{account.name}</span>
                      <SignedAmount
                        value={account.closingBalance}
                        currency={currency}
                        showPlus={false}
                      />
                    </div>
                    <Select
                      value={account.levelIsSet ? account.level : AUTOMATIC}
                      onValueChange={(value) =>
                        updateSettings.mutate({
                          liquidityLevels: {
                            [account.id]: value === AUTOMATIC ? null : (value as LiquidityLevel),
                          },
                        })
                      }
                    >
                      <SelectTrigger
                        className="hover:bg-muted text-muted-foreground dark:hover:bg-muted -ms-2 h-6 w-auto gap-1 border-transparent bg-transparent px-2 text-xs shadow-none dark:bg-transparent"
                        aria-label={t("treasury:liquidity.levelOf", { account: account.name })}
                      >
                        <SelectValue>
                          <span className={cn(account.levelIsSet && "text-foreground")}>
                            {t(`treasury:levels.${account.level}`)}
                          </span>
                          {!account.levelIsSet && (
                            <span className="ms-1 opacity-70">
                              · {t("treasury:liquidity.auto")}
                            </span>
                          )}
                        </SelectValue>
                      </SelectTrigger>
                      <SelectContent>
                        <SelectItem value={AUTOMATIC}>
                          {account.levelIsSet
                            ? t("treasury:liquidity.automatic")
                            : t("treasury:liquidity.deduced", {
                                level: t(`treasury:levels.${account.level}`),
                              })}
                        </SelectItem>
                        {LIQUIDITY_LEVELS.map((level) => (
                          <SelectItem key={level} value={level}>
                            {t(`treasury:levels.${level}`)}
                          </SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                  </div>
                </li>
              ))}
            </ul>
          </div>
        </div>
      </div>
    </DashboardCard>
  );
}
