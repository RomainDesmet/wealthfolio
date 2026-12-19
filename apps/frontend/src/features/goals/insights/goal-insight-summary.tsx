import { cn } from "@wealthfolio/ui";
import { Icons } from "@wealthfolio/ui/components/ui/icons";
import { useTranslation } from "react-i18next";
import {
  nextStepText,
  requiredReturnText,
  statusReasonText,
  TONE_TEXT,
  type InsightFormatters,
} from "./insight-text";
import type { GoalInsight } from "./types";

/** The goal card's lines: why the status, the required return, and the next step. */
export function GoalInsightSummary({
  insight,
  formatters,
}: {
  insight: GoalInsight;
  formatters: InsightFormatters;
}) {
  const { t } = useTranslation();
  const reason = statusReasonText(t, insight, formatters);
  // The card keeps the short form: the floor rate is on the detail page.
  const required = requiredReturnText(
    t,
    insight.requiredReturn.kind === "contributions_suffice"
      ? { ...insight.requiredReturn, annualRate: null }
      : insight.requiredReturn,
    formatters,
  );
  const next = nextStepText(t, insight, formatters);
  return (
    <div className="border-border/60 mt-3 space-y-1.5 border-t pt-2.5 pb-1 text-xs">
      <p
        className="text-muted-foreground line-clamp-2 leading-snug"
        data-testid="goal-insight-reason"
      >
        {reason}
      </p>
      <div className="flex items-baseline justify-between gap-3">
        <span className="text-muted-foreground shrink-0">
          {t("goals:insight.required_return.label")}
        </span>
        <span
          className={cn("min-w-0 text-end font-medium tabular-nums", TONE_TEXT[required.tone])}
          data-testid="goal-insight-required-return"
        >
          {required.text}
        </span>
      </div>
      {next && (
        <p className="text-foreground/80 flex items-start gap-1.5 leading-snug">
          <Icons.ArrowRight className="text-muted-foreground mt-0.5 size-3 shrink-0 rtl:rotate-180" />
          <span className="line-clamp-2">{next}</span>
        </p>
      )}
    </div>
  );
}
