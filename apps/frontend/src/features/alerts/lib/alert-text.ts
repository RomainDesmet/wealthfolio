import type { TFunction } from "i18next";

import { getCategoryLabel } from "@/lib/taxonomy-labels";

import type { Alert, AlertKind } from "../types";

/** What the wording needs from the app's formatting, so it follows the user's locale. */
export interface AlertFormatters {
  /** An amount with its currency; "••••" when the balances are hidden. */
  amount: (value: number, currency: string) => string;
  /** A round amount (thresholds, zero). */
  roundAmount: (value: number, currency: string) => string;
  /** A share, 0–1. */
  percent: (fraction: number) => string;
  /** A ratio such as 1.8. */
  ratio: (value: number) => string;
  /** "YYYY-MM-DD" as a short date. */
  date: (day: string) => string;
  /** "YYYY-MM" as a month and year. */
  month: (month: string) => string;
}

export interface AlertText {
  /** One line: what the figure says. */
  title: string;
  /** The figures behind it. */
  detail: string;
}

/** Where `alert.link` leads, worded for its button. */
export const LINK_LABEL_KEYS: Record<AlertKind, string> = {
  low_balance: "alerts:link.treasury",
  unusual_spending: "alerts:link.spending",
  large_debit: "alerts:link.activity",
  goal_compromised: "alerts:link.goal",
  envelope_nearly_full: "alerts:link.envelope",
  concentration: "alerts:link.holding",
  stale_account: "alerts:link.account",
};

export const KIND_LABEL_KEYS: Record<AlertKind, string> = {
  low_balance: "alerts:kind.low_balance",
  unusual_spending: "alerts:kind.unusual_spending",
  large_debit: "alerts:kind.large_debit",
  goal_compromised: "alerts:kind.goal_compromised",
  envelope_nearly_full: "alerts:kind.envelope_nearly_full",
  concentration: "alerts:kind.concentration",
  stale_account: "alerts:kind.stale_account",
};

/** The alert in the user's words: informative, never advice. */
export function alertText(t: TFunction, alert: Alert, f: AlertFormatters): AlertText {
  const currency = alert.currency ?? "";
  const amount = f.amount(alert.figure, currency);
  const reference = alert.reference ?? 0;
  const subject = alert.subject;
  switch (alert.kind) {
    case "low_balance": {
      const date = alert.date ? f.date(alert.date) : "";
      if (alert.code === "below_zero") {
        return {
          title: t("alerts:text.low_balance.below_zero.title", {
            subject,
            floor: f.roundAmount(0, currency),
            date,
          }),
          detail: t("alerts:text.low_balance.below_zero.detail", { amount }),
        };
      }
      const floor = f.roundAmount(reference, currency);
      if (alert.code === "below_threshold") {
        return {
          title: t("alerts:text.low_balance.below_threshold.title", { floor, date }),
          detail: t("alerts:text.low_balance.below_threshold.detail", { amount, subject }),
        };
      }
      return {
        title: t("alerts:text.low_balance.possibly_below.title", { floor, date }),
        detail: t("alerts:text.low_balance.possibly_below.detail", { amount, subject }),
      };
    }
    case "unusual_spending":
      return {
        title: t("alerts:text.unusual_spending.title", {
          // A built-in category reads in the user's language, as on the Spending screens.
          subject: alert.subjectId
            ? getCategoryLabel(t, "spending_categories", alert.subjectId, subject)
            : subject,
          month: alert.month ? f.month(alert.month) : "",
        }),
        detail: t("alerts:text.unusual_spending.detail", {
          amount,
          ratio: f.ratio(reference > 0 ? alert.figure / reference : 0),
          median: f.amount(reference, currency),
        }),
      };
    case "large_debit": {
      const detail = t("alerts:text.large_debit.detail", {
        date: alert.date ? f.date(alert.date) : "",
        ratio: f.ratio(reference > 0 ? alert.figure / reference : 0),
        usual: f.amount(reference, currency),
      });
      return {
        title: t("alerts:text.large_debit.title", { amount, subject }),
        detail: alert.detail ? `${detail} · ${alert.detail}` : detail,
      };
    }
    case "goal_compromised":
      return {
        title: t("alerts:text.goal_compromised.title", {
          subject,
          status: t("goals:insight.status.compromised"),
        }),
        detail:
          alert.code === "past_due"
            ? t("alerts:text.goal_compromised.past_due")
            : alert.figure > 0
              ? t("alerts:text.goal_compromised.projected", {
                  percent: f.percent(alert.figure / 100),
                })
              : t("alerts:text.goal_compromised.pace"),
      };
    case "envelope_nearly_full": {
      const percent = f.percent(reference > 0 ? alert.figure / reference : 0);
      return {
        title: t(
          alert.code === "full"
            ? "alerts:text.envelope.full_title"
            : "alerts:text.envelope.nearly_full_title",
          { subject, percent },
        ),
        detail: t("alerts:text.envelope.detail", {
          used: amount,
          limit: f.amount(reference, currency),
          year: alert.detail ?? "",
        }),
      };
    }
    case "concentration": {
      const title = t("alerts:text.concentration.title", {
        subject,
        percent: f.percent(alert.figure / 100),
      });
      const detail = t("alerts:text.concentration.detail", {
        threshold: f.percent(reference / 100),
      });
      return { title, detail: alert.detail ? `${alert.detail} · ${detail}` : detail };
    }
    case "stale_account":
      return {
        title: t("alerts:text.stale_account.title", { subject, days: alert.figure }),
        detail: t("alerts:text.stale_account.detail", {
          date: alert.date ? f.date(alert.date) : "",
        }),
      };
  }
}
