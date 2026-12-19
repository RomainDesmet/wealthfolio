import { useTranslation } from "react-i18next";

import { cn } from "@/lib/utils";
import { Icons, useDateFormatting } from "@wealthfolio/ui";

import type { ForecastAlert } from "../lib/forecast";

/** Where the projection takes money under zero, worded as a possibility, not a fact. */
export function ForecastAlerts({ alerts }: { alerts: ForecastAlert[] }) {
  const { t } = useTranslation();
  const dateFormatting = useDateFormatting();
  if (alerts.length === 0) return null;
  const formatDay = (date: string) =>
    dateFormatting.formatCalendarDate(date, { day: "numeric", month: "long" });
  return (
    <div className="space-y-2" data-testid="treasury-forecast-alerts" role="status">
      {alerts.map((alert) => (
        <p
          key={alert.accountId ?? "everyday"}
          className={cn(
            "flex items-start gap-2 rounded-md border px-3 py-2 text-xs leading-snug",
            alert.expected
              ? "border-destructive/40 bg-destructive/10 text-foreground"
              : "border-warning-subtle-border bg-warning-subtle text-warning-subtle-foreground",
          )}
        >
          <Icons.AlertTriangle className="mt-px size-3.5 shrink-0" aria-hidden />
          <span>
            {alert.expected
              ? t("treasury:forecast.alertExpected", {
                  account: alert.name,
                  date: formatDay(alert.date),
                })
              : t("treasury:forecast.alertPossible", { date: formatDay(alert.date) })}
          </span>
        </p>
      ))}
    </div>
  );
}
