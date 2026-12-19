import {
  Button,
  Icons,
  Skeleton,
  Tooltip,
  TooltipContent,
  TooltipTrigger,
  useDateFormatting,
} from "@wealthfolio/ui";
import { cardSurfaceClassName } from "@wealthfolio/ui/components/ui/card";
import { cn } from "@wealthfolio/ui/lib/utils";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { useAlerts, useDismissAlert, useRestoreAlert } from "../hooks/use-alerts";
import { KIND_LABEL_KEYS } from "../lib/alert-text";
import { ALERT_SEVERITIES, type Alert, type AlertSeverity } from "../types";
import { AlertRow, SEVERITY_TEXT } from "./alert-row";
import { AlertSettingsSheet } from "./alert-settings-sheet";

const SEVERITY_LABEL_KEYS: Record<AlertSeverity, string> = {
  ERROR: "alerts:severity.error",
  WARNING: "alerts:severity.warning",
  INFO: "alerts:severity.info",
};

const SEVERITY_DOT: Record<AlertSeverity, string> = {
  ERROR: "bg-destructive",
  WARNING: "bg-warning",
  INFO: "bg-muted-foreground",
};

/** The Santé page's alerts, by severity, with the ones already seen below. */
export function AlertsSection() {
  const { t } = useTranslation("alerts");
  const dates = useDateFormatting();
  const { data: report, isLoading, error, refetch } = useAlerts();
  const dismiss = useDismissAlert();
  const restore = useRestoreAlert();
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [showDismissed, setShowDismissed] = useState(false);
  const pendingId = dismiss.isPending
    ? dismiss.variables
    : restore.isPending
      ? restore.variables
      : null;

  const groups = ALERT_SEVERITIES.map((severity) => ({
    severity,
    alerts: report?.alerts.filter((alert) => alert.severity === severity) ?? [],
  })).filter((group) => group.alerts.length > 0);

  return (
    <section aria-labelledby="alerts-heading" className="space-y-3">
      <div className="flex items-end justify-between gap-3">
        <div className="min-w-0">
          <h2 id="alerts-heading" className="text-base font-semibold">
            {t("alerts:section.heading")}
          </h2>
          <p className="text-muted-foreground text-xs">{t("alerts:section.text")}</p>
        </div>
        <div className="flex shrink-0 items-center gap-1">
          {report && (
            <Tooltip>
              <TooltipTrigger
                render={
                  <span className="text-muted-foreground hidden cursor-default text-xs sm:inline" />
                }
              >
                {t("alerts:section.computed_at", {
                  time: dates.formatTime(report.computedAt, { hour: "2-digit", minute: "2-digit" }),
                })}
              </TooltipTrigger>
              <TooltipContent>{t("alerts:section.cache_hint")}</TooltipContent>
            </Tooltip>
          )}
          <Tooltip>
            <TooltipTrigger
              render={
                <Button
                  variant="ghost"
                  size="icon"
                  className="h-8 w-8"
                  aria-label={t("alerts:settings.open")}
                  onClick={() => setSettingsOpen(true)}
                />
              }
            >
              <Icons.Settings2 className="h-4 w-4" />
            </TooltipTrigger>
            <TooltipContent>{t("alerts:settings.open")}</TooltipContent>
          </Tooltip>
        </div>
      </div>

      {isLoading ? (
        <div className="space-y-2">
          <Skeleton className="h-14 rounded-lg" />
          <Skeleton className="h-14 rounded-lg" />
        </div>
      ) : error ? (
        <div className={cn(cardSurfaceClassName, "flex items-center gap-3 px-3 py-3 text-sm")}>
          <Icons.AlertCircle className="text-destructive-subtle-foreground h-4 w-4 shrink-0" />
          <span className="min-w-0 flex-1">{t("alerts:section.load_error")}</span>
          <Button size="sm" variant="outline" onClick={() => void refetch()}>
            {t("alerts:section.retry")}
          </Button>
        </div>
      ) : report ? (
        <>
          {groups.length === 0 ? (
            <div
              className={cn(
                cardSurfaceClassName,
                "text-muted-foreground flex items-center gap-3 px-3 py-3 text-sm",
              )}
            >
              <span className="text-success-subtle-foreground flex size-8 items-center justify-center rounded-full bg-current/12">
                <Icons.CheckCircle className="size-4" />
              </span>
              {t("alerts:section.empty")}
            </div>
          ) : (
            groups.map((group) => (
              <div key={group.severity} className={cn(cardSurfaceClassName, "overflow-hidden")}>
                <div
                  className={cn(
                    "flex items-center gap-2 px-3 pt-2.5 pb-1 text-xs font-medium",
                    SEVERITY_TEXT[group.severity],
                  )}
                >
                  <span className={cn("h-2 w-2 rounded-full", SEVERITY_DOT[group.severity])} />
                  {t(SEVERITY_LABEL_KEYS[group.severity])}
                  <span className="text-muted-foreground tabular-nums">{group.alerts.length}</span>
                </div>
                <div className="divide-y">
                  {group.alerts.map((alert) => (
                    <AlertRow
                      key={alert.id}
                      alert={alert}
                      isPending={pendingId === alert.id}
                      onDismiss={() => dismiss.mutate(alert.id)}
                    />
                  ))}
                </div>
              </div>
            ))
          )}

          {report.unavailable.length > 0 && (
            <p className="text-muted-foreground flex items-center gap-1.5 text-xs">
              <Icons.Info className="h-3.5 w-3.5 shrink-0" />
              {t("alerts:section.unavailable", {
                checks: report.unavailable.map((kind) => t(KIND_LABEL_KEYS[kind])).join(", "),
              })}
            </p>
          )}

          {report.dismissed.length > 0 && (
            <DismissedAlerts
              alerts={report.dismissed}
              open={showDismissed}
              onToggle={() => setShowDismissed((open) => !open)}
              pendingId={pendingId}
              onRestore={(id) => restore.mutate(id)}
            />
          )}
        </>
      ) : null}

      <AlertSettingsSheet
        open={settingsOpen}
        onOpenChange={setSettingsOpen}
        currency={report?.baseCurrency}
      />
    </section>
  );
}

function DismissedAlerts({
  alerts,
  open,
  onToggle,
  pendingId,
  onRestore,
}: {
  alerts: Alert[];
  open: boolean;
  onToggle: () => void;
  pendingId: string | null | undefined;
  onRestore: (id: string) => void;
}) {
  const { t } = useTranslation("alerts");
  return (
    <div className="space-y-2">
      <Button
        variant="ghost"
        size="sm"
        className="text-muted-foreground hover:text-foreground h-7 gap-1.5 px-2 text-xs"
        aria-expanded={open}
        onClick={onToggle}
      >
        <Icons.ChevronDown
          className={cn("h-3.5 w-3.5 transition-transform", !open && "-rotate-90 rtl:rotate-90")}
        />
        {t("alerts:dismissed.toggle", { n: alerts.length })}
      </Button>
      {open && (
        <div className={cn(cardSurfaceClassName, "overflow-hidden")}>
          <p className="text-muted-foreground px-3 pt-2.5 pb-1 text-xs">
            {t("alerts:dismissed.hint")}
          </p>
          <div className="divide-y">
            {alerts.map((alert) => (
              <AlertRow
                key={alert.id}
                alert={alert}
                dismissed
                isPending={pendingId === alert.id}
                onRestore={() => onRestore(alert.id)}
              />
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
