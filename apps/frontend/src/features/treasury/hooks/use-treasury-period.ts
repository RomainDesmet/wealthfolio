import { useMemo } from "react";
import { useTranslation } from "react-i18next";

import { usePersistentState } from "@/hooks/use-persistent-state";
import { useSettingsContext } from "@/lib/settings-provider";
import type { DateRange } from "@/lib/types";
import { useDateFormatting } from "@wealthfolio/ui";

import {
  DASHBOARD_INTERVAL_STORAGE_KEY,
  DASHBOARD_PERIOD_STORAGE_KEY,
  portfolioPresetForSpendingPeriod,
  rangePick,
  spendingPeriodRange,
  spendingViewForPick,
  stepDashboardPeriod,
  type DashboardPeriodPick,
  type SpendingPeriodView,
} from "@/features/spending/lib/dashboard-period-sync";
import {
  SPENDING_MONTH_STORAGE_KEY,
  addMonthsToMonthKey,
  monthLabel,
  monthRange,
  parseMonthKey,
} from "@/features/spending/lib/month-period";
import {
  INSIGHTS_PERIOD_STORAGE_KEY,
  SPENDING_INTERVAL_STORAGE_KEY,
} from "@/features/spending/lib/period-preferences";
import {
  DEFAULT_REPORTS_PERIOD,
  REPORTS_PERIODS,
  type ReportsPeriod,
} from "@/features/spending/lib/reports-period";
import {
  formatZonedDateKey,
  localDateBoundaryToISOString,
  localDateParts,
} from "@/features/spending/lib/timezone";
import { parseCalendarYear, yearLabel, yearRange } from "@/features/spending/lib/year-period";

// The Spending tab's wording for its presets, so both tabs name a period alike.
const PRESET_DESCRIPTIONS: Record<ReportsPeriod, string> = {
  "1W": "spending:tabContent.interval1W",
  MTD: "spending:tabContent.intervalMtd",
  LAST_MONTH: "spending:tabContent.intervalLastMonth",
  "3M": "spending:tabContent.interval3M",
  "6M": "spending:tabContent.interval6M",
  YTD: "spending:tabContent.intervalYtd",
  "1Y": "spending:tabContent.interval1Y",
};

const isReportsPeriod = (value: unknown): value is ReportsPeriod =>
  REPORTS_PERIODS.includes(value as ReportsPeriod);

/** A stored preset the Spending selector offers, as the Spending tab reads it back. */
function restorablePreset(value: string | null | undefined): ReportsPeriod {
  if (isReportsPeriod(value)) return value;
  if (value === "5Y" || value === "ALL") return "1Y";
  return DEFAULT_REPORTS_PERIOD;
}

/**
 * The Treasury tab's period: the one the dashboard tabs share (picked on any of
 * them), in the Spending tab's vocabulary and selector, since both tabs read
 * the same money over the same days. A pick here is shared back the way the
 * Spending tab shares its own, so switching tabs keeps the period.
 */
export function useTreasuryPeriod() {
  const { t } = useTranslation();
  const dateFormatting = useDateFormatting();
  const { settings } = useSettingsContext();
  const timezone = settings?.timezone ?? undefined;
  const todayISO = formatZonedDateKey(new Date(), timezone);

  const [sharedPick, setSharedPick] = usePersistentState<DashboardPeriodPick | null>(
    DASHBOARD_PERIOD_STORAGE_KEY,
    null,
  );
  const [persistedInterval, setPersistedInterval] = usePersistentState<string>(
    SPENDING_INTERVAL_STORAGE_KEY,
    DEFAULT_REPORTS_PERIOD,
  );
  const [persistedMonth, setPersistedMonth] = usePersistentState<string | null>(
    SPENDING_MONTH_STORAGE_KEY,
    null,
  );
  const [, setPersistedInsightPeriod] = usePersistentState<string | null>(
    INSIGHTS_PERIOD_STORAGE_KEY,
    null,
  );
  const [, setPortfolioPreset] = usePersistentState<string>(DASHBOARD_INTERVAL_STORAGE_KEY, "3M");

  const restoreCode = restorablePreset(persistedInterval);
  const view: SpendingPeriodView = useMemo(() => {
    const shared = sharedPick ? spendingViewForPick(sharedPick, todayISO) : null;
    if (shared) return shared;
    if (persistedMonth && parseMonthKey(persistedMonth))
      return { kind: "month", monthKey: persistedMonth };
    return { kind: "period", code: restoreCode };
  }, [sharedPick, todayISO, persistedMonth, restoreCode]);

  const { range, label } = useMemo((): { range: { from: Date; to: Date }; label: string } => {
    switch (view.kind) {
      case "period":
        return {
          range: spendingPeriodRange(view.code, todayISO),
          label: t(PRESET_DESCRIPTIONS[view.code]),
        };
      case "month": {
        const { from, to } = monthRange(view.monthKey);
        return {
          range: { from: from!, to: to! },
          label: monthLabel(view.monthKey, dateFormatting),
        };
      }
      case "year": {
        const { from, to } = yearRange(view.year);
        return { range: { from, to }, label: yearLabel(view.year, dateFormatting) };
      }
      case "range": {
        const { from, to } = view.range;
        const options = { month: "short", day: "numeric", year: "numeric" } as const;
        return {
          range: view.range,
          label: view.presetWindow
            ? dateFormatting.formatCalendarDateRange(
                localDateParts(from),
                localDateParts(to),
                options,
              )
            : `${dateFormatting.formatCalendarDate(localDateParts(from), options)} – ${dateFormatting.formatCalendarDate(localDateParts(to), options)}`,
        };
      }
    }
  }, [view, todayISO, t, dateFormatting]);

  const bounds = useMemo(
    () => ({
      startDate: localDateBoundaryToISOString(range.from, "start", timezone),
      endDate: localDateBoundaryToISOString(range.to, "end", timezone),
    }),
    [range, timezone],
  );

  const selectPreset = (code: ReportsPeriod) => {
    setPersistedInterval(code);
    setPersistedMonth(null);
    setPersistedInsightPeriod(code);
    setSharedPick({ kind: "spending", code });
    setPortfolioPreset(portfolioPresetForSpendingPeriod(code));
  };
  const selectMonth = (monthKey: string | null) => {
    setPersistedMonth(monthKey);
    if (monthKey) setSharedPick({ kind: "month", monthKey });
    else selectPreset(restoreCode);
  };
  const selectYear = (year: number | null) => {
    if (year === null) return selectPreset(restoreCode);
    if (parseCalendarYear(year, todayISO) === null) return;
    setPersistedMonth(null);
    setSharedPick({ kind: "year", year });
  };
  const selectRange = (next: DateRange | undefined) => {
    if (next && (!next.from || !next.to)) return;
    setPersistedMonth(null);
    if (next?.from && next.to) setSharedPick(rangePick({ from: next.from, to: next.to }));
    else if (view.kind === "range" && view.presetWindow) setSharedPick(view.presetWindow.preset);
    else selectPreset(restoreCode);
  };

  const navigationPick: DashboardPeriodPick =
    view.kind === "period"
      ? { kind: "spending", code: view.code }
      : view.kind === "month"
        ? { kind: "month", monthKey: view.monthKey }
        : view.kind === "year"
          ? { kind: "year", year: view.year }
          : view.presetWindow
            ? { ...rangePick(view.range), presetWindow: view.presetWindow }
            : (view.preset ?? rangePick(view.range));
  const step = (direction: -1 | 1) => stepDashboardPeriod(navigationPick, direction, todayISO);
  const applyPick = (next: DashboardPeriodPick) => {
    if (next.kind === "spending") selectPreset(next.code);
    else if (next.kind === "month") selectMonth(next.monthKey);
    else if (next.kind === "year") selectYear(next.year);
    else {
      setPersistedMonth(null);
      setSharedPick(next);
    }
  };

  const selectedPreset =
    view.kind === "period"
      ? view.code
      : view.kind === "range" && isReportsPeriod(view.preset?.code)
        ? view.preset.code
        : null;

  return {
    todayISO,
    range,
    label,
    /** The report request's bounds: the first and last instants of the local days. */
    bounds,
    selector: {
      value: selectedPreset,
      onValueChange: selectPreset,
      customMonth: view.kind === "month" ? view.monthKey : null,
      customRange: view.kind === "range" ? view.range : undefined,
      customYear: view.kind === "year" ? view.year : null,
      maxYear: Number(todayISO.slice(0, 4)) - 1,
      onCustomYearChange: selectYear,
      selectionLabel: view.kind === "month" || view.kind === "year" ? label : undefined,
      // Same bound as the Spending picker: the current month is This month there.
      maxMonth: addMonthsToMonthKey(todayISO.slice(0, 7), -1),
      onCustomMonthChange: selectMonth,
      onCustomRangeChange: selectRange,
    },
    navigation: {
      label,
      previousDisabled: !step(-1),
      nextDisabled: !step(1),
      onStep: (direction: -1 | 1) => {
        const next = step(direction);
        if (next) applyPick(next);
      },
    },
  };
}
