import { getIncomeForecast } from "@/adapters";
import { TickerAvatar } from "@/components/ticker-avatar";
import {
  ChartTooltipBox,
  ChartTooltipRow,
  ChartTooltipTitle,
} from "@/features/treasury/components/chart-tooltip";
import { useIsMobileViewport } from "@/hooks";
import { useBalancePrivacy } from "@/hooks/use-balance-privacy";
import { QueryKeys } from "@/lib/query-keys";
import type {
  AccountScope,
  PassiveIncomeCadence,
  PassiveIncomeForecast,
  PassiveIncomePayment,
} from "@/lib/types";
import { cn } from "@/lib/utils";
import {
  AmountDisplay,
  AnimatedToggleGroup,
  Badge,
  Tooltip,
  TooltipContent,
  TooltipTrigger,
  useAmountFormatting,
  useDateFormatting,
  useNumberFormatting,
} from "@wealthfolio/ui";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@wealthfolio/ui/components/ui/card";
import { ChartContainer, ChartTooltip } from "@wealthfolio/ui/components/ui/chart";
import {
  Empty,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@wealthfolio/ui/components/ui/empty";
import { Icons } from "@wealthfolio/ui/components/ui/icons";
import { Skeleton } from "@wealthfolio/ui/components/ui/skeleton";
import { useQuery } from "@tanstack/react-query";
import { useId, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Bar, BarChart, CartesianGrid, XAxis, YAxis } from "recharts";

import { accountRows, confirmedOf, paymentBasis, type ForecastLens } from "./income-forecast-data";
import { UnconvertedCurrenciesNotice } from "./unconverted-currencies-notice";

/** The income page's colours: dividends first, interest second. */
const DIVIDEND_COLOR = "var(--chart-1)";
const INTEREST_COLOR = "var(--chart-2)";
/** Payments the list shows before "show all". */
const LIST_PREVIEW = 6;

/**
 * Analyses › Income: the passive income expected over the coming twelve months, month by
 * month, beside the history — the interest of the savings accounts and the dividends of
 * the holdings held today, what is confirmed told apart from what is estimated.
 */
export function IncomeForecastSection({ accountFilter }: { accountFilter: AccountScope }) {
  const { t } = useTranslation();
  const { data, isLoading, error } = useQuery<PassiveIncomeForecast, Error>({
    queryKey: [QueryKeys.INCOME_FORECAST, accountFilter],
    queryFn: () => getIncomeForecast(accountFilter),
  });

  if (isLoading) {
    return (
      <div className="grid gap-6 md:grid-cols-3" data-testid="income-forecast-loading">
        <Card className="md:col-span-2">
          <CardHeader>
            <Skeleton className="h-5 w-40" />
            <Skeleton className="h-4 w-56" />
          </CardHeader>
          <CardContent>
            <Skeleton className="h-64 w-full" />
          </CardContent>
        </Card>
        <Card>
          <CardHeader>
            <Skeleton className="h-5 w-40" />
          </CardHeader>
          <CardContent className="space-y-3">
            {Array.from({ length: LIST_PREVIEW }, (_, index) => (
              <Skeleton key={index} className="h-9 w-full" />
            ))}
          </CardContent>
        </Card>
      </div>
    );
  }
  if (error || !data) {
    return (
      <p className="text-muted-foreground text-sm">
        {t("income:forecast.failed", { error: error?.message ?? t("income:unknown_error") })}
      </p>
    );
  }
  return (
    <>
      <UnconvertedCurrenciesNotice
        currencies={data.calculationQuality.missingFxCurrencies}
        baseCurrency={data.baseCurrency}
      />
      <section className="grid gap-6 md:grid-cols-3" aria-label={t("income:forecast.title")}>
        <ForecastChartCard forecast={data} />
        <UpcomingPaymentsCard forecast={data} />
      </section>
    </>
  );
}

function useCadenceLabel() {
  const { t } = useTranslation();
  return (cadence: PassiveIncomeCadence | null) =>
    cadence ? t(`income:forecast.cadence.${cadence}`) : null;
}

function ForecastChartCard({ forecast }: { forecast: PassiveIncomeForecast }) {
  const { t } = useTranslation();
  const { isBalanceHidden } = useBalancePrivacy();
  const isMobile = useIsMobileViewport();
  const { formatCompactAmount, formatAmount } = useAmountFormatting();
  const { formatCalendarDate } = useDateFormatting();
  const [lens, setLens] = useState<ForecastLens>("source");
  const patternId = useId().replace(/:/g, "");
  const currency = forecast.baseCurrency;
  const byAccount = useMemo(() => accountRows(forecast), [forecast]);
  const hasPayments = forecast.payments.length > 0;
  const showLens = byAccount.accounts.length > 1;
  const effectiveLens = showLens ? lens : "source";
  const estimated = forecast.total - forecast.confirmedTotal;
  const chartData = useMemo<Record<string, string | number>[]>(
    () =>
      effectiveLens === "source" ? forecast.months.map((month) => ({ ...month })) : byAccount.rows,
    [effectiveLens, forecast.months, byAccount.rows],
  );

  const lenses = [
    { value: "source" as const, label: t("income:forecast.lens_source") },
    { value: "account" as const, label: t("income:forecast.lens_account") },
  ];
  const amount = (value: number) => (isBalanceHidden ? "••••" : formatAmount(value, currency));
  // The axis marks the new year with its short form ("janv. 27"), the tooltip in full; a
  // phone has room for the months' initials only.
  const monthLabel = (month: string, style: "narrow" | "short" | "long") =>
    formatCalendarDate(`${month}-01`, {
      calendar: "gregory",
      month: style,
      ...(style === "long"
        ? { year: "numeric" as const }
        : style === "short" && month.endsWith("-01")
          ? { year: "2-digit" as const }
          : {}),
    });
  const endLabel = formatCalendarDate(forecast.endDate, {
    calendar: "gregory",
    month: "long",
    year: "numeric",
  });
  const firstMonth = forecast.months[0]?.month;

  return (
    <Card className="flex flex-col md:col-span-2" data-testid="income-forecast-chart">
      <CardHeader className="pb-2">
        <div className="flex flex-wrap items-start justify-between gap-x-3 gap-y-2">
          <div className="min-w-0 flex-1 basis-60">
            <CardTitle className="text-sm font-medium">{t("income:forecast.title")}</CardTitle>
            <CardDescription className="text-xs md:text-sm">
              {t("income:forecast.subtitle", { end: endLabel })}
            </CardDescription>
          </div>
          {showLens && hasPayments && (
            <AnimatedToggleGroup
              className="shrink-0"
              variant="secondary"
              size="xs"
              items={lenses}
              value={lens}
              onValueChange={setLens}
            />
          )}
        </div>
      </CardHeader>
      <CardContent className="flex flex-1 flex-col gap-3 px-4 md:px-6">
        {!hasPayments ? (
          <ForecastEmpty forecast={forecast} />
        ) : (
          <>
            <div className="flex flex-wrap items-end justify-between gap-x-6 gap-y-2">
              <div>
                <div className="text-muted-foreground text-xs">
                  {t("income:forecast.total_label")}
                </div>
                <div className="text-2xl font-bold tabular-nums" data-testid="forecast-total">
                  <AmountDisplay
                    value={forecast.total}
                    currency={currency}
                    isHidden={isBalanceHidden}
                  />
                </div>
                <div className="text-muted-foreground text-xs">
                  {forecast.confirmedTotal > 0
                    ? t("income:forecast.confirmed_part", {
                        amount: amount(forecast.confirmedTotal),
                      })
                    : t("income:forecast.all_estimated")}
                </div>
              </div>
              {effectiveLens === "source" && (
                <ul className="text-muted-foreground flex flex-wrap items-center gap-x-4 gap-y-1 text-xs">
                  {forecast.interestTotal > 0 && (
                    <LegendItem color={INTEREST_COLOR} label={t("income:forecast.interest")} />
                  )}
                  {forecast.dividendsTotal > 0 && (
                    <LegendItem color={DIVIDEND_COLOR} label={t("income:forecast.dividends")} />
                  )}
                  {estimated > 0 && (
                    <li className="flex items-center gap-1.5">
                      <svg aria-hidden className="size-2.5 rounded-[2px]" viewBox="0 0 10 10">
                        <rect width="10" height="10" fill="currentColor" fillOpacity={0.15} />
                        <path d="M-2 8 L8 -2 M2 12 L12 2" stroke="currentColor" strokeWidth={1.6} />
                      </svg>
                      {t("income:forecast.legend_estimated")}
                    </li>
                  )}
                </ul>
              )}
            </div>
            <ChartContainer
              config={{
                interest: { label: t("income:forecast.interest"), color: INTEREST_COLOR },
                dividends: { label: t("income:forecast.dividends"), color: DIVIDEND_COLOR },
              }}
              className="h-56 w-full md:h-64"
              data-no-swipe-drag
            >
              <BarChart
                data={chartData}
                margin={{ left: 0, right: 4, top: 8, bottom: 0 }}
                barCategoryGap="22%"
              >
                <defs>
                  {[
                    ["interest", INTEREST_COLOR],
                    ["dividends", DIVIDEND_COLOR],
                  ].map(([name, color]) => (
                    <pattern
                      key={name}
                      id={`${patternId}-${name}`}
                      patternUnits="userSpaceOnUse"
                      width="6"
                      height="6"
                      patternTransform="rotate(45)"
                    >
                      <rect width="6" height="6" fill={color} fillOpacity={0.28} />
                      <line x1="0" y1="0" x2="0" y2="6" stroke={color} strokeWidth="3" />
                    </pattern>
                  ))}
                </defs>
                <CartesianGrid vertical={false} strokeDasharray="3 3" opacity={0.3} />
                <XAxis
                  dataKey="month"
                  tickLine={false}
                  axisLine={false}
                  tickMargin={8}
                  interval={0}
                  tick={{ fontSize: "0.6875rem" }}
                  tickFormatter={(value: string) =>
                    monthLabel(value, isMobile ? "narrow" : "short")
                  }
                />
                <YAxis
                  tickLine={false}
                  axisLine={false}
                  width={52}
                  tick={{ fontSize: "0.6875rem" }}
                  tickFormatter={(value: number) =>
                    isBalanceHidden ? "••" : formatCompactAmount(value, currency, false)
                  }
                />
                <ChartTooltip
                  cursor={{ fill: "var(--muted)", opacity: 0.5, radius: 4 }}
                  content={({ active, label }) => {
                    if (!active || typeof label !== "string") return null;
                    const month = forecast.months.find((m) => m.month === label);
                    if (!month) return null;
                    const title = `${monthLabel(label, "long")}${
                      label === firstMonth ? ` · ${t("income:forecast.from_tomorrow")}` : ""
                    }`;
                    return (
                      <ChartTooltipBox>
                        <ChartTooltipTitle>{title}</ChartTooltipTitle>
                        {effectiveLens === "source" ? (
                          <>
                            {month.interestConfirmed + month.interestEstimated > 0 && (
                              <ChartTooltipRow
                                color={INTEREST_COLOR}
                                label={t("income:forecast.interest")}
                                value={amount(month.interestConfirmed + month.interestEstimated)}
                              />
                            )}
                            {month.dividendsConfirmed + month.dividendsEstimated > 0 && (
                              <ChartTooltipRow
                                color={DIVIDEND_COLOR}
                                label={t("income:forecast.dividends")}
                                value={amount(month.dividendsConfirmed + month.dividendsEstimated)}
                              />
                            )}
                          </>
                        ) : (
                          byAccount.accounts
                            .map((account, index) => ({
                              account,
                              index,
                              value: Number(
                                byAccount.rows.find((row) => row.month === label)?.[account.id] ??
                                  0,
                              ),
                            }))
                            .filter(({ value }) => value > 0)
                            .map(({ account, index, value }) => (
                              <ChartTooltipRow
                                key={account.id}
                                color={accountColor(index)}
                                label={account.name}
                                value={amount(value)}
                              />
                            ))
                        )}
                        <ChartTooltipRow
                          strong
                          label={t("income:forecast.total")}
                          value={amount(month.total)}
                        />
                        {month.total > 0 && (
                          <div className="text-muted-foreground mt-0.5">
                            {confirmedOf(month) >= month.total - 0.005
                              ? t("income:forecast.month_confirmed")
                              : confirmedOf(month) > 0
                                ? t("income:forecast.month_partly_confirmed", {
                                    amount: amount(confirmedOf(month)),
                                  })
                                : t("income:forecast.month_estimated")}
                          </div>
                        )}
                      </ChartTooltipBox>
                    );
                  }}
                />
                {effectiveLens === "source"
                  ? [
                      ["interestConfirmed", INTEREST_COLOR],
                      ["interestEstimated", `url(#${patternId}-interest)`],
                      ["dividendsConfirmed", DIVIDEND_COLOR],
                      ["dividendsEstimated", `url(#${patternId}-dividends)`],
                    ].map(([key, fill]) => (
                      <Bar
                        key={key}
                        dataKey={key}
                        stackId="forecast"
                        fill={fill}
                        maxBarSize={28}
                        className="transition-opacity hover:opacity-85"
                      />
                    ))
                  : byAccount.accounts.map((account, index) => (
                      <Bar
                        key={account.id}
                        dataKey={account.id}
                        stackId="forecast"
                        fill={accountColor(index)}
                        maxBarSize={28}
                        className="transition-opacity hover:opacity-85"
                      />
                    ))}
              </BarChart>
            </ChartContainer>
            {effectiveLens === "account" && (
              <ul className="text-muted-foreground flex flex-wrap gap-x-4 gap-y-1 text-xs">
                {byAccount.accounts.map((account, index) => (
                  <LegendItem key={account.id} color={accountColor(index)} label={account.name} />
                ))}
              </ul>
            )}
            {forecast.dividendLookupsFailed.length > 0 && (
              <p className="text-muted-foreground text-xs">
                {t("income:forecast.lookups_failed", {
                  symbols: forecast.dividendLookupsFailed.join(", "),
                })}
              </p>
            )}
            <p className="text-muted-foreground text-xs">{t("income:forecast.disclaimer")}</p>
          </>
        )}
      </CardContent>
    </Card>
  );
}

function accountColor(index: number) {
  return `var(--chart-${(index % 9) + 1})`;
}

function LegendItem({ color, label }: { color: string; label: string }) {
  return (
    <li className="flex min-w-0 items-center gap-1.5">
      <span aria-hidden className="size-2.5 shrink-0 rounded-[2px]" style={{ background: color }} />
      <span className="truncate">{label}</span>
    </li>
  );
}

function ForecastEmpty({ forecast }: { forecast: PassiveIncomeForecast }) {
  const { t } = useTranslation();
  return (
    <Empty className="mx-auto flex h-64 max-w-120 items-center justify-center">
      <EmptyHeader>
        <EmptyMedia variant="icon">
          <Icons.CalendarDots className="size-8" />
        </EmptyMedia>
        <EmptyTitle>{t("income:forecast.empty_title")}</EmptyTitle>
        <EmptyDescription>
          {forecast.interestHistoryCount > 0
            ? t("income:forecast.empty_irregular")
            : t("income:forecast.empty_none")}
        </EmptyDescription>
      </EmptyHeader>
    </Empty>
  );
}

function UpcomingPaymentsCard({ forecast }: { forecast: PassiveIncomeForecast }) {
  const { t } = useTranslation();
  const [expanded, setExpanded] = useState(false);
  const payments = expanded ? forecast.payments : forecast.payments.slice(0, LIST_PREVIEW);

  return (
    <Card className="flex flex-col" data-testid="income-forecast-upcoming">
      <CardHeader className="pb-2">
        <CardTitle className="text-sm font-medium">{t("income:forecast.upcoming_title")}</CardTitle>
      </CardHeader>
      <CardContent className="flex flex-1 flex-col px-2 md:px-3">
        {forecast.payments.length === 0 ? (
          <p className="text-muted-foreground px-1 py-4 text-sm">
            {t("income:forecast.upcoming_empty")}
          </p>
        ) : (
          <>
            <ul
              className={cn("space-y-0.5", expanded && "max-h-96 overflow-y-auto pe-1")}
              data-testid="income-forecast-payments"
            >
              {payments.map((payment, index) => (
                <PaymentRow
                  key={`${payment.date}-${payment.accountId}-${payment.assetId ?? payment.recurrenceId ?? index}`}
                  payment={payment}
                  currency={forecast.baseCurrency}
                />
              ))}
            </ul>
            {forecast.payments.length > LIST_PREVIEW && (
              <button
                type="button"
                className="text-muted-foreground hover:text-foreground mt-2 self-start rounded-md px-2 py-1 text-xs transition-colors"
                onClick={() => setExpanded((value) => !value)}
              >
                {expanded
                  ? t("income:forecast.show_less")
                  : t("income:forecast.show_all", { total: forecast.payments.length })}
              </button>
            )}
          </>
        )}
      </CardContent>
    </Card>
  );
}

function PaymentRow({ payment, currency }: { payment: PassiveIncomePayment; currency: string }) {
  const { t } = useTranslation();
  const { isBalanceHidden } = useBalancePrivacy();
  const { formatCalendarDate } = useDateFormatting();
  const cadenceLabel = useCadenceLabel();
  const cadence = cadenceLabel(payment.cadence);
  const isInterest = payment.source === "interest";
  const title = isInterest ? payment.accountName : payment.label;
  const subtitle = [isInterest ? t("income:forecast.interest") : payment.accountName, cadence]
    .filter(Boolean)
    .join(" · ");

  return (
    <Tooltip>
      <TooltipTrigger
        render={<li />}
        className="hover:bg-muted/60 flex cursor-default items-center gap-2 rounded-md px-1.5 py-1.5 transition-colors"
      >
        <div className="w-9 shrink-0 text-center leading-tight">
          <div className="text-sm font-semibold tabular-nums">
            {formatCalendarDate(payment.date, { calendar: "gregory", day: "numeric" })}
          </div>
          <div className="text-muted-foreground text-[0.6875rem]">
            {formatCalendarDate(payment.date, { calendar: "gregory", month: "short" })}
          </div>
        </div>
        {isInterest ? (
          <span
            aria-hidden
            className="flex size-7 shrink-0 items-center justify-center rounded-full"
            style={{ background: `color-mix(in srgb, ${INTEREST_COLOR} 18%, transparent)` }}
          >
            <Icons.PiggyBank className="size-4" style={{ color: INTEREST_COLOR }} />
          </span>
        ) : (
          <TickerAvatar
            symbol={payment.symbol ?? payment.label}
            assetId={payment.assetId ?? undefined}
            className="size-7 shrink-0"
          />
        )}
        <div className="min-w-0 flex-1 leading-tight">
          <p className="truncate text-sm font-medium">
            <bdi>{title}</bdi>
          </p>
          <p className="text-muted-foreground truncate text-xs">
            <bdi>{subtitle}</bdi>
          </p>
        </div>
        <div className="flex shrink-0 flex-col items-end gap-0.5">
          <span className="text-sm font-medium tabular-nums">
            {(payment.status === "estimated" || !payment.amountIsKnown) && (
              <span className="text-muted-foreground">≈ </span>
            )}
            <AmountDisplay value={payment.amount} currency={currency} isHidden={isBalanceHidden} />
          </span>
          <StatusBadge payment={payment} />
        </div>
      </TooltipTrigger>
      <TooltipContent className="bg-popover text-popover-foreground w-72 max-w-[calc(100vw-2rem)] rounded-lg border px-3 py-2 shadow-md">
        <PaymentDetails payment={payment} currency={currency} />
      </TooltipContent>
    </Tooltip>
  );
}

function StatusBadge({ payment }: { payment: PassiveIncomePayment }) {
  const { t } = useTranslation();
  return payment.status === "confirmed" ? (
    <Badge variant="success-subtle" className="px-1.5 py-0 text-[0.625rem]">
      {t("income:forecast.confirmed")}
    </Badge>
  ) : (
    <Badge variant="outline" className="text-muted-foreground px-1.5 py-0 text-[0.625rem]">
      {t("income:forecast.estimated")}
    </Badge>
  );
}

/** What the payment rests on: the compact tooltip of a row. */
function PaymentDetails({
  payment,
  currency,
}: {
  payment: PassiveIncomePayment;
  currency: string;
}) {
  const { t } = useTranslation();
  const { isBalanceHidden } = useBalancePrivacy();
  const { formatAmount, formatPrice } = useAmountFormatting();
  const { formatQuantity } = useNumberFormatting();
  const { formatCalendarDate } = useDateFormatting();
  const basis = paymentBasis(payment);
  const date = (value: string) =>
    formatCalendarDate(value, {
      calendar: "gregory",
      day: "numeric",
      month: "long",
      year: "numeric",
    });
  const money = (value: number, code = currency) =>
    isBalanceHidden ? "••••" : formatAmount(value, code);

  return (
    <div className="space-y-0.5">
      <ChartTooltipTitle>
        {payment.dateIsPayment
          ? date(payment.date)
          : t("income:forecast.ex_date_on", { date: date(payment.date) })}
      </ChartTooltipTitle>
      <div className="text-foreground font-medium">
        <bdi>{payment.source === "interest" ? payment.accountName : payment.label}</bdi>
      </div>
      {payment.source === "dividend" &&
        payment.quantity !== null &&
        payment.amountPerShare !== null && (
          <ChartTooltipRow
            label={t("income:forecast.per_share", {
              quantity: isBalanceHidden ? "••" : formatQuantity(payment.quantity),
              perShare: isBalanceHidden
                ? "••"
                : formatPrice(payment.amountPerShare, payment.nativeCurrency),
            })}
            value={money(payment.nativeAmount, payment.nativeCurrency)}
          />
        )}
      {payment.nativeCurrency !== currency && (
        <ChartTooltipRow label={currency} value={money(payment.amount)} />
      )}
      {payment.dateIsPayment && payment.exDate && payment.exDate !== payment.date && (
        <ChartTooltipRow label={t("income:forecast.date_ex")} value={date(payment.exDate)} />
      )}
      {payment.source === "interest" && payment.label && (
        <ChartTooltipRow label={t("income:forecast.usual_label")} value={payment.label} />
      )}
      <div className="text-muted-foreground mt-1">
        {basis.key === "estimate_interest_range" || basis.key === "estimate_interest_last_range"
          ? t(`income:forecast.basis.${basis.key}`, {
              min: money(basis.min),
              max: money(basis.max),
            })
          : t(`income:forecast.basis.${basis.key}`)}
      </div>
      {!payment.dateIsPayment && (
        <div className="text-muted-foreground">{t("income:forecast.date_ex_note")}</div>
      )}
    </div>
  );
}
