import { useCallback, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router-dom";

import { DashboardCard } from "@/components/dashboard-card";
import { PrivacyToggle } from "@/components/privacy-toggle";
import { CashFlowStrip } from "@/features/spending/components/cash-flow-strip";
import { PeriodNavigation } from "@/features/spending/components/period-navigation";
import { SpendingPeriodSelector } from "@/features/spending/components/spending-period-toggle";
import { useSpendingSettings } from "@/features/spending/hooks/use-spending-settings";
import {
  useActiveSpendingFilterCaption,
  useSpendingViewFilter,
} from "@/features/spending/hooks/use-spending-view-filter";
import { buildCashflowUrl } from "@/features/spending/lib/navigation";
import { SPENDING_FILTERS_SETTINGS_PATH } from "@/features/spending/lib/spending-filter";
import { SPENDING_THEME, themeBg } from "@/features/spending/lib/theme";
import { useSettingsContext } from "@/lib/settings-provider";
import Balance from "@/pages/dashboard/balance";
import { Icons, Skeleton } from "@wealthfolio/ui";

import { useTreasuryPeriod } from "../hooks/use-treasury-period";
import { useTreasuryReport } from "../hooks/use-treasury-report";
import {
  isNoticeableUnexplained,
  treasuryMonthRowId,
  type ReconciliationLine,
} from "../lib/reconciliation";
import type { TreasuryRequest } from "../types";
import { forecastAlerts } from "../lib/forecast";
import { ChargesCard } from "./charges-card";
import { ForecastAlerts } from "./forecast-alert";
import { ForecastCard } from "./forecast-card";
import { LiquidityCard } from "./liquidity-card";
import { LowPointsCard } from "./low-points-card";
import { ReconciliationList } from "./reconciliation-list";
import { ReserveCard } from "./reserve-card";
import { SignedAmount } from "./signed-amount";
import { TreasuryBalanceChart } from "./treasury-balance-chart";
import { TreasuryMonthsTable } from "./treasury-months-table";
import { TransfersCard } from "./transfers-card";

// Same destination as the Spending tab's cash-flow figures.
const CASHFLOW_HREF = "/insights?tab=spending&stage=where#cashflow";

/**
 * The dashboard's Treasury tab: the real balance of the accounts tracked for
 * spending over the shared period and how many months of spending it covers;
 * what moved it — the Spending tab's own income, spending and saving, what those
 * leave out and what no activity explains; where the cash sits, how low it gets,
 * what moves between the user's own accounts, and the interest, fees and taxes.
 */
export default function TreasuryTabContent() {
  const { t } = useTranslation();
  const { settings } = useSettingsContext();
  const period = useTreasuryPeriod();
  const theme = SPENDING_THEME;
  const {
    accountIds: trackedAccountIds,
    excludedCategoryIds,
    isLoading: spendingSettingsLoading,
  } = useSpendingSettings();
  // The Spending views' account filter applies; its category filter cannot:
  // every expense weighs on the balance.
  const { filter } = useSpendingViewFilter();
  const filterCaption = useActiveSpendingFilterCaption();
  const accountIds = filter.accountIds;

  const request = useMemo<TreasuryRequest>(
    () => ({ ...period.bounds, ...(accountIds ? { accountIds } : {}) }),
    [period.bounds, accountIds],
  );
  const { data: report, isLoading, isError, refetch } = useTreasuryReport(request);
  const currency = report?.baseCurrency ?? settings?.baseCurrency ?? "USD";
  const flows = report?.flows;
  const change = report ? report.closingBalance - report.openingBalance : 0;

  const [expandedMonth, setExpandedMonth] = useState<string | null>(null);
  const openMonth = useCallback((month: string) => {
    setExpandedMonth(month);
    requestAnimationFrame(() =>
      document
        .getElementById(treasuryMonthRowId(month))
        ?.scrollIntoView({ behavior: "smooth", block: "nearest" }),
    );
  }, []);

  const hrefFor = useCallback(
    (line: ReconciliationLine, from: string, to: string) =>
      buildCashflowUrl({
        startDate: from,
        endDate: to,
        accountIds,
        types: line.types,
        categoryId:
          line.excludedCategories && excludedCategoryIds.length > 0
            ? excludedCategoryIds.join(",")
            : null,
      }),
    [accountIds, excludedCategoryIds],
  );
  const monthHref = useCallback(
    (from: string, to: string) => buildCashflowUrl({ startDate: from, endDate: to, accountIds }),
    [accountIds],
  );

  const hasNoTrackedAccounts = !spendingSettingsLoading && trackedAccountIds.length === 0;
  const showCategoryNote = filter.categoryIds !== null;
  const missingFxCurrencies = report?.calculationQuality?.missingFxCurrencies ?? [];

  return (
    <div className="flex min-h-screen flex-col" data-testid="treasury-tab">
      {isError && (
        <div className="border-warning-subtle-border bg-warning-subtle text-warning-subtle-foreground mx-4 mt-2 flex items-center justify-between gap-2 rounded-md border px-3 py-1.5 text-xs md:mx-6 lg:mx-8">
          <span className="font-semibold">{t("treasury:loadError")}</span>
          <button
            type="button"
            onClick={() => void refetch()}
            className="text-foreground hover:underline"
          >
            {t("common:retry")}
          </button>
        </div>
      )}

      <div className="px-4 pt-2 pb-6 md:px-6 md:pb-2 lg:px-8">
        <div className="flex flex-col gap-4 sm:flex-row sm:items-end sm:justify-between sm:gap-8">
          <div className="min-w-0">
            <div
              className="flex max-w-full flex-wrap items-center gap-x-1"
              data-testid="dashboard-period-header"
            >
              <div
                className="text-muted-foreground/80 text-2xs font-semibold tracking-[0.12em] uppercase"
                data-testid="dashboard-period-caption"
              >
                {t("treasury:caption")} · {period.label}
                {filterCaption && filter.accountIds !== null && (
                  <>
                    {" · "}
                    <Link
                      to={SPENDING_FILTERS_SETTINGS_PATH}
                      className="text-foreground/80 hover:text-foreground hover:underline"
                    >
                      {filterCaption}
                    </Link>
                  </>
                )}
              </div>
              <PeriodNavigation navigation={period.navigation} />
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <Balance
                isLoading={isLoading}
                targetValue={report?.closingBalance ?? 0}
                currency={currency}
                displayCurrency={true}
              />
              <PrivacyToggle variant="ghost" />
            </div>
            <div className="text-md flex min-h-5 flex-wrap items-baseline gap-x-2">
              {isLoading ? (
                <Skeleton className="mt-1 h-4 w-56" />
              ) : report && report.accountIds.length > 0 ? (
                <>
                  <SignedAmount
                    value={change}
                    currency={currency}
                    colored
                    className="text-sm font-light lg:text-base"
                  />
                  <span className="text-muted-foreground text-sm font-light">
                    {t("treasury:header.since")}{" "}
                    <SignedAmount
                      value={report.openingBalance}
                      currency={currency}
                      showPlus={false}
                    />
                  </span>
                </>
              ) : null}
            </div>
          </div>
          <CashFlowStrip
            income={flows?.income ?? 0}
            spending={flows?.spending ?? 0}
            saving={flows?.saved ?? 0}
            fromSavings={flows?.fromSavings ?? 0}
            currency={currency}
            isLoading={isLoading}
            incomeHref={CASHFLOW_HREF}
            spendingHref={CASHFLOW_HREF}
            savingHref={CASHFLOW_HREF}
          />
        </div>
      </div>

      <div
        className="flex grow flex-col"
        style={{
          backgroundImage: `linear-gradient(to top, ${themeBg(theme, 0.3)}, ${themeBg(theme, 0.15)} 50%, transparent 100%)`,
        }}
      >
        <div className="h-70">
          {isLoading ? (
            <Skeleton className="h-full w-full" />
          ) : report && report.dailyBalances.length > 0 ? (
            <TreasuryBalanceChart
              days={report.dailyBalances}
              openingBalance={report.openingBalance}
              currency={currency}
              onSelectMonth={openMonth}
            />
          ) : (
            <div className="flex h-full flex-col items-center justify-center">
              <Icons.Wallet className="text-muted-foreground/30 mb-3 h-12 w-12" />
              <p className="text-muted-foreground text-sm">{t("treasury:chart.empty")}</p>
            </div>
          )}
          <div className="flex w-full justify-center">
            <SpendingPeriodSelector
              className="pointer-events-auto relative z-20 w-full max-w-screen-sm sm:max-w-screen-md md:max-w-2xl lg:max-w-3xl"
              {...period.selector}
              isLoading={isLoading}
            />
          </div>
        </div>

        <div className="@container grow px-4 pt-24 pb-[var(--mobile-nav-total-offset)] md:px-6 md:pt-20 md:pb-6 lg:px-10 lg:pt-24 lg:pb-8">
          {hasNoTrackedAccounts ? (
            <div className="space-y-2 py-6 text-center">
              <p className="text-muted-foreground text-sm">{t("treasury:empty.noAccounts")}</p>
              <Link
                to="/settings/spending"
                className="text-foreground inline-flex text-xs underline-offset-4 hover:underline"
              >
                {t("spending:tabContent.openSpendingSettings")}
              </Link>
            </div>
          ) : (
            <div className="flex flex-col gap-8">
              {report && report.accountIds.length > 0 && (
                <ForecastAlerts alerts={forecastAlerts(report.forecast, report.accounts)} />
              )}
              {/* At a glance: how long the cash lasts, and what moved it; where it heads comes next. */}
              <div className="grid gap-6 @min-[53rem]:grid-cols-2 @min-[53rem]:gap-x-12">
                <div className="flex min-w-0 flex-col">
                  {isLoading || !report ? (
                    <Skeleton className="h-48 w-full rounded-lg" />
                  ) : report.accountIds.length > 0 ? (
                    <ReserveCard reserve={report.reserve} currency={currency} />
                  ) : null}
                </div>
                <div className="flex min-w-0 flex-col">
                  <DashboardCard title={t("treasury:reconciliation.title")} stretch>
                    {isLoading || !report || !flows ? (
                      <Skeleton className="h-56 w-full rounded-lg" />
                    ) : (
                      <>
                        <ReconciliationList
                          flows={flows}
                          openingBalance={report.openingBalance}
                          closingBalance={report.closingBalance}
                          startDate={report.startDate}
                          endDate={report.endDate}
                          currency={currency}
                          hrefFor={(line) => hrefFor(line, report.startDate, report.endDate)}
                        />
                        {isNoticeableUnexplained(flows.unexplained) && (
                          <p
                            className="border-warning-subtle-border bg-warning-subtle text-warning-subtle-foreground mt-3 rounded-md border px-3 py-2 text-xs leading-snug"
                            data-testid="treasury-unexplained-notice"
                          >
                            {t("treasury:reconciliation.unexplainedNotice")}
                          </p>
                        )}
                        <p className="text-muted-foreground mt-3 text-xs leading-snug">
                          {t("treasury:reconciliation.sameAsSpending")}
                          {showCategoryNote &&
                            ` ${t("treasury:reconciliation.categoryFilterNote")}`}
                        </p>
                        {missingFxCurrencies.length > 0 && (
                          <p className="text-muted-foreground mt-2 text-xs leading-snug">
                            {t("treasury:reconciliation.missingFx", {
                              currencies: missingFxCurrencies.join(", "),
                            })}
                          </p>
                        )}
                      </>
                    )}
                  </DashboardCard>
                </div>
              </div>

              {isLoading || !report ? (
                <Skeleton className="h-80 w-full rounded-lg" />
              ) : report.accountIds.length > 0 ? (
                <>
                  <ForecastCard
                    forecast={report.forecast}
                    accounts={report.accounts}
                    currency={currency}
                  />
                  <LiquidityCard
                    accounts={report.accounts}
                    days={report.dailyBalances}
                    currency={currency}
                  />
                  <LowPointsCard
                    accounts={report.accounts}
                    days={report.dailyBalances}
                    currency={currency}
                  />
                  <TransfersCard
                    transfers={report.transfers}
                    accounts={report.transferAccounts}
                    months={report.months}
                    currency={currency}
                  />
                  <ChargesCard
                    charges={report.charges}
                    accounts={report.accounts}
                    currency={currency}
                  />
                </>
              ) : null}
              <DashboardCard title={t("treasury:months.title")} subtitle={period.label}>
                {isLoading || !report ? (
                  <Skeleton className="h-65 w-full rounded-lg" />
                ) : report.months.length === 0 ? (
                  <p className="text-muted-foreground py-6 text-center text-sm">
                    {t("treasury:chart.empty")}
                  </p>
                ) : (
                  <TreasuryMonthsTable
                    months={report.months}
                    totals={report.flows}
                    openingBalance={report.openingBalance}
                    closingBalance={report.closingBalance}
                    currency={currency}
                    expandedMonth={expandedMonth}
                    onToggleMonth={(month) =>
                      setExpandedMonth((open) => (open === month ? null : month))
                    }
                    hrefFor={hrefFor}
                    monthHref={monthHref}
                  />
                )}
              </DashboardCard>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
