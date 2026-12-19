import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Area, ComposedChart, Line, ReferenceLine, Tooltip, XAxis, YAxis } from "recharts";

import { DashboardCard } from "@/components/dashboard-card";
import { SPENDING_THEME, tint } from "@/features/spending/lib/theme";
import { AnimatedToggleGroup, Icons, useDateFormatting } from "@wealthfolio/ui";
import { ChartContainer, type ChartConfig } from "@wealthfolio/ui/components/ui/chart";

import { useTreasurySettings, useUpdateTreasurySettings } from "../hooks/use-treasury-settings";
import {
  FORECAST_HORIZONS,
  forecastPoints,
  type ForecastHorizon,
  type ForecastPoint,
} from "../lib/forecast";
import type { TreasuryAccount, TreasuryForecast } from "../types";
import { ChartTooltipBox, ChartTooltipRow, ChartTooltipTitle } from "./chart-tooltip";
import { SignedAmount } from "./signed-amount";

const SHOWN_OPERATIONS = 8;

interface ForecastCardProps {
  forecast: TreasuryForecast;
  accounts: TreasuryAccount[];
  currency: string;
}

/**
 * Where the everyday money is heading over the next 30 to 90 days: the recurring
 * operations found in the history, plus how the rest usually moved over as many days in
 * the past year, with the range eight windows in ten stayed in. Each recurring operation
 * can be set aside when it was found wrongly.
 */
export function ForecastCard({ forecast, accounts, currency }: ForecastCardProps) {
  const { t } = useTranslation();
  const dateFormatting = useDateFormatting();
  const { settings } = useTreasurySettings();
  const updateSettings = useUpdateTreasurySettings();
  const [horizon, setHorizon] = useState<ForecastHorizon>(30);
  const [showAll, setShowAll] = useState(false);
  const [showDismissed, setShowDismissed] = useState(false);

  const names = useMemo(
    () => new Map(accounts.map((account) => [account.id, account.name])),
    [accounts],
  );
  const points = useMemo(() => forecastPoints(forecast, horizon), [forecast, horizon]);
  const ranged = forecast.everyday.ranged;
  const end = points.at(-1);
  const until = end?.date ?? forecast.startDate;
  // The saved choices, which change at the click, before the report is computed again.
  const dismissedIds = new Set(settings.dismissedRecurrences);
  const operations = forecast.operations.filter(
    (operation) => operation.date <= until && !dismissedIds.has(operation.recurrenceId),
  );
  const shownOperations = showAll ? operations : operations.slice(0, SHOWN_OPERATIONS);
  const dismissed = forecast.recurrences.filter((recurrence) => dismissedIds.has(recurrence.id));
  const cadenceOf = new Map(forecast.recurrences.map((r) => [r.id, r.cadence]));
  // Only interest recurs without the bank's wording: named here, never by its type code.
  const labelOf = (label: string) => label || t("treasury:forecast.unlabelledInterest");

  const dismiss = (id: string) => updateSettings.mutate({ dismissRecurrences: [id] });
  const restore = (id: string) => updateSettings.mutate({ restoreRecurrences: [id] });
  const formatDay = (date: string) =>
    dateFormatting.formatCalendarDate(date, { day: "numeric", month: "short" });
  const chartConfig = {
    expected: { label: t("treasury:forecast.expected") },
  } satisfies ChartConfig;

  return (
    <DashboardCard
      title={t("treasury:forecast.title")}
      action={
        <AnimatedToggleGroup<string>
          size="sm"
          value={String(horizon)}
          onValueChange={(value) => setHorizon(Number(value) as ForecastHorizon)}
          aria-label={t("treasury:forecast.horizon")}
          items={FORECAST_HORIZONS.map((days) => ({
            value: String(days),
            label: t("treasury:forecast.daysShort", { days }),
          }))}
        />
      }
    >
      <div className="@container" data-testid="treasury-forecast">
        <div className="grid gap-5 @min-[46rem]:grid-cols-2 @min-[46rem]:gap-8">
          <div className="min-w-0 space-y-4">
            {end && (
              <p className="text-sm" data-testid="treasury-forecast-summary">
                {t("treasury:forecast.summaryPrefix", { count: horizon })}{" "}
                <SignedAmount
                  value={end.expected}
                  currency={currency}
                  showPlus={false}
                  className="font-medium"
                />{" "}
                {ranged && (
                  <span className="text-muted-foreground">
                    {t("treasury:forecast.between")}{" "}
                    <SignedAmount value={end.low} currency={currency} showPlus={false} />{" "}
                    {t("treasury:forecast.and")}{" "}
                    <SignedAmount value={end.high} currency={currency} showPlus={false} />
                  </span>
                )}
              </p>
            )}

            {points.length > 1 && (
              <ChartContainer config={chartConfig} className="h-44 w-full" data-no-swipe-drag>
                <ComposedChart data={points} margin={{ top: 6, right: 8, left: 8, bottom: 0 }}>
                  <XAxis
                    dataKey="date"
                    axisLine={false}
                    tickLine={false}
                    interval="preserveStartEnd"
                    minTickGap={24}
                    height={18}
                    tick={{ fill: "var(--muted-foreground)", fontSize: "0.6875rem" }}
                    tickFormatter={formatDay}
                  />
                  <YAxis hide domain={["dataMin", "dataMax"]} />
                  <ReferenceLine y={0} stroke="var(--destructive)" strokeOpacity={0.5} />
                  <Tooltip
                    cursor={{ stroke: "var(--muted-foreground)", strokeOpacity: 0.35 }}
                    isAnimationActive={false}
                    content={({ active, payload }) => {
                      const point = payload?.[0]?.payload as ForecastPoint | undefined;
                      if (!active || !point) return null;
                      return (
                        <ChartTooltipBox>
                          <ChartTooltipTitle>{formatDay(point.date)}</ChartTooltipTitle>
                          <ChartTooltipRow
                            strong
                            label={t("treasury:forecast.expected")}
                            value={
                              <SignedAmount
                                value={point.expected}
                                currency={currency}
                                showPlus={false}
                              />
                            }
                          />
                          {ranged && (
                            <ChartTooltipRow
                              label={t("treasury:forecast.range")}
                              value={
                                <>
                                  <SignedAmount
                                    value={point.low}
                                    currency={currency}
                                    showPlus={false}
                                  />
                                  {" … "}
                                  <SignedAmount
                                    value={point.high}
                                    currency={currency}
                                    showPlus={false}
                                  />
                                </>
                              }
                            />
                          )}
                        </ChartTooltipBox>
                      );
                    }}
                  />
                  {ranged && (
                    <Area
                      dataKey={(point: ForecastPoint) => [point.low, point.high]}
                      stroke="none"
                      fill={tint(SPENDING_THEME.deep, 0.15)}
                      isAnimationActive={false}
                      activeDot={false}
                    />
                  )}
                  <Line
                    type="monotone"
                    dataKey="expected"
                    stroke={SPENDING_THEME.deep}
                    strokeWidth={1.75}
                    strokeDasharray="5 3"
                    dot={false}
                    activeDot={{ r: 4, strokeWidth: 2, stroke: "var(--background)" }}
                    isAnimationActive={false}
                  />
                </ComposedChart>
              </ChartContainer>
            )}

            <p className="text-muted-foreground text-xs leading-snug">
              {t("treasury:forecast.honesty")}
              {!ranged && ` ${t("treasury:forecast.noRange")}`}
            </p>
          </div>
          <div className="min-w-0 space-y-3">
            <div>
              <div className="mb-1 text-sm font-medium">{t("treasury:forecast.operations")}</div>
              {operations.length === 0 ? (
                <p className="text-muted-foreground text-xs">
                  {t("treasury:forecast.noOperations")}
                </p>
              ) : (
                <ul
                  className="divide-border/60 divide-y text-sm"
                  data-testid="treasury-forecast-operations"
                >
                  {shownOperations.map((operation) => (
                    <li
                      key={`${operation.recurrenceId}-${operation.date}`}
                      className="group hover:bg-muted/40 -mx-2 flex items-center gap-3 rounded-md px-2 py-1.5 transition-colors"
                    >
                      <span className="text-muted-foreground w-14 shrink-0 text-xs tabular-nums">
                        {formatDay(operation.date)}
                      </span>
                      <span className="min-w-0 flex-1">
                        <span className="block truncate" title={labelOf(operation.label)}>
                          {labelOf(operation.label)}
                        </span>
                        <span className="text-muted-foreground block truncate text-xs">
                          {names.get(operation.accountId) ?? operation.accountId}
                          {" · "}
                          {t(
                            `treasury:forecast.cadence.${cadenceOf.get(operation.recurrenceId) ?? "monthly"}`,
                          )}
                        </span>
                      </span>
                      <SignedAmount value={operation.amount} currency={currency} colored />
                      <button
                        type="button"
                        className="text-muted-foreground hover:text-foreground hover:bg-muted rounded p-1 opacity-60 transition group-hover:opacity-100"
                        aria-label={t("treasury:forecast.dismiss", {
                          label: labelOf(operation.label),
                        })}
                        title={t("treasury:forecast.dismissTitle")}
                        onClick={() => dismiss(operation.recurrenceId)}
                      >
                        <Icons.Close className="size-3.5" />
                      </button>
                    </li>
                  ))}
                </ul>
              )}
              {operations.length > SHOWN_OPERATIONS && (
                <button
                  type="button"
                  className="text-muted-foreground hover:text-foreground mt-1 text-xs hover:underline"
                  onClick={() => setShowAll((all) => !all)}
                >
                  {showAll
                    ? t("treasury:forecast.showFewer")
                    : t("treasury:forecast.showAll", { count: operations.length })}
                </button>
              )}
            </div>

            {dismissed.length > 0 && (
              <div className="text-xs">
                <button
                  type="button"
                  className="text-muted-foreground hover:text-foreground hover:underline"
                  onClick={() => setShowDismissed((open) => !open)}
                  aria-expanded={showDismissed}
                >
                  {t("treasury:forecast.dismissed", { count: dismissed.length })}
                </button>
                {showDismissed && (
                  <ul className="mt-1 space-y-1" data-testid="treasury-forecast-dismissed">
                    {dismissed.map((recurrence) => (
                      <li key={recurrence.id} className="flex items-center gap-2">
                        <span className="text-muted-foreground min-w-0 flex-1 truncate line-through">
                          {labelOf(recurrence.label)}
                        </span>
                        <SignedAmount
                          value={recurrence.amount}
                          currency={currency}
                          className="text-muted-foreground"
                        />
                        <button
                          type="button"
                          className="hover:bg-muted rounded px-1.5 py-0.5"
                          onClick={() => restore(recurrence.id)}
                        >
                          {t("treasury:forecast.restore")}
                        </button>
                      </li>
                    ))}
                  </ul>
                )}
              </div>
            )}
          </div>
        </div>
      </div>
    </DashboardCard>
  );
}
