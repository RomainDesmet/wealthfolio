import type { GoalProgressStatus, RequiredReturnDTO } from "@/lib/types";
import type { GoalInsight } from "./types";

type TFn = (key: string, options?: Record<string, unknown>) => string;

/** How the texts write numbers: amounts in the goal's currency (masked when balances
 * are hidden), percents, and a month such as « mars 2029 ». */
export interface InsightFormatters {
  amount: (value: number) => string;
  percent: (value: number, digits?: number) => string;
  /** A plain number, up to one decimal (« 4,5 »). */
  number: (value: number) => string;
  month: (isoDate: string) => string;
}

export type InsightTone = "positive" | "neutral" | "negative" | "muted";

/** The text colour of each tone. */
export const TONE_TEXT: Record<InsightTone, string> = {
  positive: "text-success",
  neutral: "text-foreground",
  negative: "text-destructive",
  muted: "text-muted-foreground",
};

export function statusLabel(t: TFn, status: GoalProgressStatus): string {
  return t(`goals:insight.status.${status}`);
}

export function statusTone(status: GoalProgressStatus): InsightTone {
  switch (status) {
    case "reached":
    case "ahead":
    case "on_track":
      return "positive";
    case "compromised":
      return "negative";
    default:
      return "muted";
  }
}

/** One line: why the status is what it is. */
export function statusReasonText(t: TFn, insight: GoalInsight, fmt: InsightFormatters): string {
  switch (insight.statusReason) {
    case "projected_share":
      return t("goals:insight.reason.projected_share", {
        percent: fmt.percent(insight.projectedRatio ?? 0, 0),
      });
    case "past_due":
      return t("goals:insight.reason.past_due", {
        percent: fmt.percent(insight.projectedRatio ?? 0, 0),
      });
    case "no_target_date":
      // « À préciser »: the pace has nothing to be judged against until a date is set.
      return insight.projectedCompletionDate
        ? t("goals:insight.reason.no_target_date_completion", {
            date: fmt.month(insight.projectedCompletionDate),
          })
        : t("goals:insight.reason.no_target_date");
    case "success_probability":
      return t("goals:insight.reason.success_probability", {
        percent: fmt.percent(insight.successProbability ?? 0, 0),
        age: insight.planningHorizonAge ?? "—",
      });
    default:
      return t(`goals:insight.reason.${insight.statusReason}`);
  }
}

/** The required return, worded: a rate, « déjà atteint », « impossible… »… */
export function requiredReturnText(
  t: TFn,
  required: RequiredReturnDTO,
  fmt: Pick<InsightFormatters, "percent">,
): { text: string; tone: InsightTone } {
  const rate = required.annualRate;
  switch (required.kind) {
    case "rate":
      return {
        text: t("goals:insight.required_return.rate", { rate: fmt.percent(rate ?? 0, 1) }),
        tone: "neutral",
      };
    case "contributions_suffice":
      return {
        text:
          rate == null
            ? t("goals:insight.required_return.contributions_suffice")
            : t("goals:insight.required_return.contributions_suffice_down_to", {
                rate: fmt.percent(rate, 1),
              }),
        tone: "positive",
      };
    case "impossible":
      return { text: t("goals:insight.required_return.impossible"), tone: "negative" };
    case "already_reached":
      return { text: t("goals:insight.required_return.already_reached"), tone: "positive" };
    case "past_date":
      return { text: t("goals:insight.required_return.past_date"), tone: "muted" };
    case "no_target_date":
      return { text: t("goals:insight.required_return.no_target_date"), tone: "muted" };
    case "negative_value":
      return { text: t("goals:insight.required_return.negative_value"), tone: "muted" };
    default:
      return { text: t("goals:insight.required_return.not_applicable"), tone: "muted" };
  }
}

/** What the numbers point to, as information (never « vous devriez… »). */
export function nextStepText(t: TFn, insight: GoalInsight, fmt: InsightFormatters): string | null {
  switch (insight.nextStep) {
    case "raise_monthly": {
      const required = insight.requiredMonthlyContribution ?? 0;
      const extra = Math.max(0, required - (insight.monthlyContribution ?? 0));
      if (insight.goalType === "retirement") {
        return t("goals:insight.next.raise_monthly_retirement", { amount: fmt.amount(required) });
      }
      const base = t("goals:insight.next.raise_monthly", {
        amount: fmt.amount(required),
        extra: fmt.amount(extra),
      });
      return insight.projectedCompletionDate
        ? `${base} ${t("goals:insight.next.or_later", {
            date: fmt.month(insight.projectedCompletionDate),
          })}`
        : base;
    }
    case "keep_pace":
      if (!insight.projectedCompletionDate) return t("goals:insight.next.keep_pace_undated");
      return insight.status === "ahead"
        ? t("goals:insight.next.keep_pace_ahead", {
            date: fmt.month(insight.projectedCompletionDate),
          })
        : t("goals:insight.next.keep_pace", {
            date: fmt.month(insight.projectedCompletionDate),
          });
    case "none":
      return null;
    default:
      return t(`goals:insight.next.${insight.nextStep}`);
  }
}
