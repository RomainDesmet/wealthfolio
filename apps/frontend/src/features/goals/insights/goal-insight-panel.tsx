import { Card, cn } from "@wealthfolio/ui";
import { Icons } from "@wealthfolio/ui/components/ui/icons";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { GoalStatusChip } from "./goal-status-chip";
import {
  nextStepText,
  requiredReturnText,
  statusReasonText,
  TONE_TEXT,
  type InsightFormatters,
} from "./insight-text";
import type { GoalInsight, MonthlySpendingReference } from "./types";

function Metric({
  label,
  value,
  detail,
  valueClassName,
  testId,
}: {
  label: string;
  value: ReactNode;
  detail?: ReactNode;
  valueClassName?: string;
  testId?: string;
}) {
  return (
    <div className="hover:bg-muted/30 min-w-0 px-5 py-3.5 transition-colors">
      <p className="text-muted-foreground text-2xs font-medium tracking-[0.12em] uppercase">
        {label}
      </p>
      <p
        className={cn("mt-1 text-base leading-tight font-semibold tabular-nums", valueClassName)}
        data-testid={testId}
      >
        {value}
      </p>
      {detail && <p className="text-muted-foreground mt-1 text-xs leading-snug">{detail}</p>}
    </div>
  );
}

/** « Où en est cet objectif » : status, why, required return and monthly contribution,
 * and the next step the numbers point to. */
export function GoalInsightPanel({
  insight,
  typeLabel,
  formatters,
  monthlySpending,
}: {
  insight: GoalInsight;
  typeLabel: string;
  formatters: InsightFormatters;
  monthlySpending?: MonthlySpendingReference | null;
}) {
  const { t } = useTranslation();
  const reason = statusReasonText(t, insight, formatters);
  const required = requiredReturnText(t, insight.requiredReturn, formatters);
  const next = nextStepText(t, insight, formatters);
  const isRetirement = insight.goalType === "retirement";
  const isEmergencyFund = insight.goalType === "emergency_fund";
  const perMonth = (amount: number) =>
    t("goals:insight.per_month", { amount: formatters.amount(amount) });

  const thirdMetric = isRetirement ? (
    <Metric
      label={t("goals:insight.metric.success_probability")}
      value={
        insight.successProbability == null ? "—" : formatters.percent(insight.successProbability, 0)
      }
      detail={t("goals:insight.metric.success_probability_detail")}
    />
  ) : insight.targetDate && insight.projectedRatio != null ? (
    <Metric
      label={t("goals:insight.metric.projected_share")}
      value={formatters.percent(insight.projectedRatio, 0)}
      valueClassName={insight.projectedRatio >= 1 ? "text-success" : "text-destructive"}
      detail={t("goals:insight.metric.projected_share_detail", {
        date: formatters.month(insight.targetDate),
      })}
    />
  ) : (
    <Metric
      label={t("goals:insight.metric.completion")}
      value={
        insight.projectedCompletionDate ? formatters.month(insight.projectedCompletionDate) : "—"
      }
      detail={t("goals:insight.metric.completion_detail")}
    />
  );

  return (
    <Card className="overflow-hidden p-0" data-testid="goal-insight-panel">
      <div className="space-y-2 p-5">
        <div className="flex flex-wrap items-center gap-2">
          <GoalStatusChip status={insight.status} />
          <span className="text-muted-foreground text-xs font-medium tracking-[0.15em] uppercase">
            {typeLabel}
          </span>
        </div>
        <p className="text-base leading-snug font-medium" data-testid="goal-insight-reason">
          {reason}
        </p>
        {isEmergencyFund && (
          <p className="text-muted-foreground text-xs leading-relaxed">
            {monthlySpending
              ? t("goals:insight.emergency.basis", {
                  months: formatters.number(insight.reserveMonths ?? 0),
                  amount: formatters.amount(monthlySpending.averageMonthlySpending),
                  from: monthlySpending.averageFrom
                    ? formatters.month(`${monthlySpending.averageFrom}-01`)
                    : "—",
                  to: monthlySpending.averageTo
                    ? formatters.month(`${monthlySpending.averageTo}-01`)
                    : "—",
                })
              : t("goals:insight.emergency.no_spending")}
          </p>
        )}
      </div>
      <div className="border-border grid grid-cols-1 divide-y border-t sm:grid-cols-3 sm:divide-x sm:divide-y-0 rtl:sm:divide-x-reverse">
        <Metric
          label={t("goals:insight.required_return.label")}
          value={required.text}
          valueClassName={TONE_TEXT[required.tone]}
          testId="goal-insight-required-return"
          detail={
            insight.assumedAnnualReturn != null
              ? t("goals:insight.metric.assumed_return", {
                  rate: formatters.percent(insight.assumedAnnualReturn, 1),
                })
              : undefined
          }
        />
        <Metric
          label={t("goals:insight.metric.required_monthly")}
          value={
            insight.requiredMonthlyContribution == null
              ? "—"
              : perMonth(insight.requiredMonthlyContribution)
          }
          detail={
            insight.monthlyContribution != null
              ? t("goals:insight.metric.planned_monthly", {
                  amount: perMonth(insight.monthlyContribution),
                })
              : undefined
          }
        />
        {thirdMetric}
      </div>
      {next && (
        <div
          className="border-border bg-muted/30 flex items-start gap-2 border-t px-5 py-3 text-sm"
          data-testid="goal-insight-next-step"
        >
          <Icons.Info className="text-muted-foreground mt-0.5 size-4 shrink-0" aria-hidden />
          <span className="leading-snug">{next}</span>
        </div>
      )}
    </Card>
  );
}
