import { useAlertsBadge } from "@/features/alerts/hooks/use-alerts";
import { useHealthStatus } from "@/hooks/use-health";
import { cn } from "@/lib/utils";
import { Icons } from "@wealthfolio/ui/components/ui/icons";
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from "@wealthfolio/ui";
import { Link } from "react-router-dom";
import { useTranslation } from "react-i18next";
import type { HealthSeverity } from "@/lib/types";

const SEVERITY_COLORS: Record<HealthSeverity, string> = {
  CRITICAL: "text-destructive-subtle-foreground",
  ERROR: "text-destructive-subtle-foreground",
  WARNING: "text-warning-subtle-foreground",
  INFO: "text-muted-foreground",
};

// A 32px tinted circle; on touch and narrow screens an invisible layer gives it a 48px tap area.
const BADGE_CLASS =
  "relative flex size-8 shrink-0 items-center justify-center rounded-full bg-current/15 pointer-coarse:after:absolute pointer-coarse:after:-inset-2 max-lg:after:absolute max-lg:after:-inset-2";

/**
 * Status badge beside a headline amount that links to Health Center. Hidden when
 * there are no health issues and no alerts.
 */
export function HealthStatusIndicator() {
  const { t } = useTranslation(["common", "alerts"]);
  const { data: status, isLoading } = useHealthStatus();
  // What the server computed: opening a dashboard never starts the computation itself.
  const { data: alerts } = useAlertsBadge();

  const counts = {
    critical: status?.issueCounts.CRITICAL ?? 0,
    error: status?.issueCounts.ERROR ?? 0,
    warning: status?.issueCounts.WARNING ?? 0,
    info: status?.issueCounts.INFO ?? 0,
  };
  const totalIssues =
    isLoading || !status ? 0 : counts.critical + counts.error + counts.warning + counts.info;
  const alertCounts = alerts?.counts ?? { error: 0, warning: 0, info: 0 };
  const totalAlerts = alertCounts.error + alertCounts.warning + alertCounts.info;

  if (totalIssues === 0 && totalAlerts === 0) return null;

  // Issues and alerts share the scale: the badge takes the most severe of both.
  const highestSeverity: HealthSeverity =
    counts.critical > 0
      ? "CRITICAL"
      : counts.error > 0 || alertCounts.error > 0
        ? "ERROR"
        : counts.warning > 0 || alertCounts.warning > 0
          ? "WARNING"
          : "INFO";

  const summaryParts: string[] = [];
  if (counts.critical > 0)
    summaryParts.push(t("common:component.issue_critical", { count: counts.critical }));
  if (counts.error > 0)
    summaryParts.push(t("common:component.issue_error", { count: counts.error }));
  if (counts.warning > 0)
    summaryParts.push(t("common:component.issue_warning", { count: counts.warning }));
  if (counts.info > 0) summaryParts.push(t("common:component.issue_info", { count: counts.info }));
  const summaryText = summaryParts.join(", ");
  const alertsText = (
    [
      ["error", alertCounts.error],
      ["warning", alertCounts.warning],
      ["info", alertCounts.info],
    ] as const
  )
    .filter(([, n]) => n > 0)
    .map(([severity, n]) => t("alerts:badge.count", { label: t(`alerts:severity.${severity}`), n }))
    .join(", ");
  const ariaText = [summaryText, alertsText].filter(Boolean).join(", ");

  const badgeClassName = cn(BADGE_CLASS, SEVERITY_COLORS[highestSeverity]);

  return (
    <TooltipProvider>
      <Tooltip>
        <TooltipTrigger
          delay={300}
          render={
            <Link
              to="/health"
              title={t("common:component.data_status")}
              aria-label={`${t("common:component.health_issues")}: ${ariaText}`}
              className={badgeClassName}
            />
          }
        >
          <Icons.AlertTriangle className="size-4" />
        </TooltipTrigger>
        <TooltipContent side="bottom" className="max-w-70">
          <div className="space-y-1">
            {totalIssues > 0 && (
              <>
                <p className="font-medium">{t("common:component.health_issues")}</p>
                <p className="text-background/70 text-xs">{summaryText}</p>
              </>
            )}
            {totalAlerts > 0 && (
              <>
                <p className="font-medium">{t("alerts:badge.title")}</p>
                <p className="text-background/70 text-xs">{alertsText}</p>
              </>
            )}
          </div>
        </TooltipContent>
      </Tooltip>
    </TooltipProvider>
  );
}
