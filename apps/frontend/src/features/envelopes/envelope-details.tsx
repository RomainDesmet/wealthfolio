import type { ReactNode } from "react";
import { Trans, useTranslation } from "react-i18next";

import {
  PrivacyAmount,
  useAmountFormatting,
  useBalancePrivacy,
  useDateFormatting,
  useNumberFormatting,
} from "@wealthfolio/ui";
import { ExternalLink } from "@wealthfolio/ui/components/ui/external-link";
import { Progress } from "@wealthfolio/ui/components/ui/progress";

import { cn } from "@/lib/utils";
import type { CeilingFill, EnvelopeFees, Seniority } from "@/lib/types";

import { seniorityDuration } from "./envelope-labels";
import { enteredFees, fillRatio, isPercentFee } from "./envelope-model";

/** Seniority and the next milestone: « 3 ans et 4 mois — 5 ans le 12/03/2029 ». */
export function SeniorityLine({
  seniority,
  className,
}: {
  seniority: Seniority;
  className?: string;
}) {
  const { t } = useTranslation();
  const dates = useDateFormatting();
  const milestone = seniority.milestone;
  return (
    <span className={className}>
      {seniorityDuration(t, seniority)}
      {milestone && (
        <>
          {" — "}
          {t(
            milestone.reached
              ? "settings:envelopes.seniority.milestone_reached"
              : "settings:envelopes.seniority.milestone_upcoming",
            { count: milestone.years, date: dates.formatCalendarDate(milestone.date) },
          )}
        </>
      )}
    </span>
  );
}

/** Entered envelope fees, « Gestion 0,6 %/an · Garde 20 €/an ». */
export function FeesSummary({
  fees,
  currency,
  className,
}: {
  fees: EnvelopeFees;
  currency: string;
  className?: string;
}) {
  const { t } = useTranslation();
  const numbers = useNumberFormatting();
  const amounts = useAmountFormatting();
  const entered = enteredFees(fees);
  if (entered.length === 0) {
    return <span className={className}>{t("settings:envelopes.fees.none")}</span>;
  }
  return (
    <span className={className}>
      {entered
        .map(({ key, value }) =>
          t(`settings:envelopes.fees.${key}`, {
            value: isPercentFee(key)
              ? numbers.formatPercent(value / 100, { digits: value % 1 === 0 ? 0 : 2 })
              : amounts.formatAmount(value, currency),
          }),
        )
        .join(" · ")}
    </span>
  );
}

/**
 * How full the envelope's ceiling is, in informative words only. The ceiling
 * is a public figure; what is used and left follows balance privacy.
 */
export function CeilingFillView({
  fill,
  compact = false,
}: {
  fill: CeilingFill;
  compact?: boolean;
}) {
  const { t } = useTranslation();
  const numbers = useNumberFormatting();
  const amounts = useAmountFormatting();
  const dates = useDateFormatting();
  const { isBalanceHidden } = useBalancePrivacy();
  const ratio = fillRatio(fill);
  // The backend never lets what is left go below zero: past the ceiling
  // (interest on a livret), show by how much instead.
  const over = fill.used != null && fill.used > fill.ceiling;
  const label =
    fill.kind === "COMBINED_DEPOSIT_CEILING"
      ? t("settings:envelopes.fill.label_combined")
      : fill.basis === "BALANCE"
        ? t("settings:envelopes.fill.label_balance")
        : t("settings:envelopes.fill.label_deposits");
  const percent =
    ratio == null ? null : isBalanceHidden ? "••" : numbers.formatPercent(ratio, { digits: 0 });
  const ceiling = amounts.formatAmount(fill.ceiling, fill.currency);
  return (
    <div className="space-y-1.5">
      <div className="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-0.5 text-sm">
        <span className="text-muted-foreground">{label}</span>
        <span className="font-medium">
          {percent == null
            ? t("settings:envelopes.fill.unknown")
            : t("settings:envelopes.fill.percent", { percent })}
        </span>
      </div>
      <Progress
        value={ratio == null || isBalanceHidden ? null : Math.min(ratio, 1) * 100}
        aria-label={label}
        className="h-1.5"
      />
      <div className="text-muted-foreground flex flex-wrap justify-between gap-x-3 gap-y-0.5 text-xs">
        <span>
          {fill.used == null ? (
            t("settings:envelopes.fill.ceiling_only", { ceiling })
          ) : (
            <Trans
              i18nKey="settings:envelopes.fill.used_of"
              values={{ ceiling }}
              components={{ used: <PrivacyAmount value={fill.used} currency={fill.currency} /> }}
            />
          )}
        </span>
        {fill.remaining != null && (
          <span className={cn(over && "text-foreground font-medium")}>
            <Trans
              i18nKey={over ? "settings:envelopes.fill.above" : "settings:envelopes.fill.remaining"}
              components={{
                amount: (
                  <PrivacyAmount
                    value={over ? (fill.used ?? 0) - fill.ceiling : fill.remaining}
                    currency={fill.currency}
                  />
                ),
              }}
            />
          </span>
        )}
      </div>
      {!compact && <FillNotes fill={fill} formatDate={(date) => dates.formatCalendarDate(date)} />}
    </div>
  );
}

function FillNotes({ fill, formatDate }: { fill: CeilingFill; formatDate: (d: string) => string }) {
  const { t } = useTranslation();
  const amounts = useAmountFormatting();
  const notes = fill.notes ?? [];
  const lines: ReactNode[] = notes.map((note) => (
    <li key={note}>{t(`settings:envelopes.notes.${note}`)}</li>
  ));
  if (fill.sharedCeiling) {
    lines.push(
      <li key="shared">
        <Trans
          i18nKey="settings:envelopes.fill.shared_ceiling"
          values={{ ceiling: amounts.formatAmount(fill.sharedCeiling.ceiling, fill.currency) }}
          components={{
            used: <PrivacyAmount value={fill.sharedCeiling.used} currency={fill.currency} />,
          }}
        />
      </li>,
    );
  }
  if (fill.valuedOn) {
    lines.push(
      <li key="valued">
        {t("settings:envelopes.fill.valued_on", { date: formatDate(fill.valuedOn) })}
      </li>,
    );
  }
  if (fill.baselineAmount != null && fill.countedFrom) {
    lines.push(
      <li key="baseline">
        <Trans
          i18nKey="settings:envelopes.fill.baseline"
          components={{
            amount: <PrivacyAmount value={fill.baselineAmount} currency={fill.currency} />,
          }}
        />
      </li>,
    );
  }
  lines.push(
    <li key="rule">
      {t("settings:envelopes.fill.rule_of", { date: formatDate(fill.ruleEffectiveFrom) })}
      {fill.ruleSourceUrl && (
        <>
          {" · "}
          <ExternalLink
            href={fill.ruleSourceUrl}
            target="_blank"
            rel="noreferrer"
            className="underline underline-offset-4"
          >
            {t("settings:envelopes.fill.source")}
          </ExternalLink>
        </>
      )}
    </li>,
  );
  return <ul className="text-muted-foreground space-y-0.5 text-xs">{lines}</ul>;
}
