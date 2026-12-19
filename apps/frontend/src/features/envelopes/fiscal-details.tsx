// Shared pieces of « Fiscalité et frais »: the latent tax and fee breakdowns,
// the next milestone, and the notes, for the Analyses tab and the account card.
import type { ReactNode } from "react";
import { Trans, useTranslation } from "react-i18next";

import { PrivacyAmount } from "@wealthfolio/ui";
import { Tooltip, TooltipContent, TooltipTrigger } from "@wealthfolio/ui/components/ui/tooltip";

import { cn } from "@/lib/utils";

import { seniorityDuration } from "./envelope-labels";
import { projectionFor, useRate } from "./fiscal-format";
import type { AccountFiscal, FeeEstimate, LatentTax } from "./fiscal-types";

/** A small hover card: compact, one fact per line. */
export function InfoTip({
  children,
  content,
  className,
}: {
  children: ReactNode;
  content: ReactNode;
  className?: string;
}) {
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <span
            tabIndex={0}
            className={cn(
              "decoration-muted-foreground/40 cursor-help underline decoration-dotted underline-offset-4",
              className,
            )}
          />
        }
      >
        {children}
      </TooltipTrigger>
      <TooltipContent className="max-w-72 text-xs leading-relaxed">{content}</TooltipContent>
    </Tooltip>
  );
}

/** How the latent tax is made: gain, income tax, social charges, notes. */
export function TaxBreakdown({ tax, currency }: { tax: LatentTax; currency: string }) {
  const { t } = useTranslation();
  const rate = useRate();
  const notes = tax.notes ?? [];
  return (
    <div className="space-y-1">
      {tax.gain != null && (
        <Row label={t("settings:envelopes.fiscal.breakdown.gain")}>
          <PrivacyAmount value={tax.gain} currency={currency} />
        </Row>
      )}
      {tax.allowanceUsed != null && tax.allowanceUsed > 0 && (
        <Row label={t("settings:envelopes.fiscal.breakdown.allowance")}>
          <PrivacyAmount value={-tax.allowanceUsed} currency={currency} />
        </Row>
      )}
      {tax.incomeTaxPct != null && (
        <Row
          label={t("settings:envelopes.fiscal.breakdown.income_tax", {
            rate: rate(tax.incomeTaxPct),
          })}
        >
          <PrivacyAmount value={tax.incomeTax} currency={currency} />
        </Row>
      )}
      {tax.socialChargesPct != null && (
        <Row
          label={t("settings:envelopes.fiscal.breakdown.social_charges", {
            rate: rate(tax.socialChargesPct),
          })}
        >
          <PrivacyAmount value={tax.socialCharges} currency={currency} />
        </Row>
      )}
      {notes.length > 0 && (
        <ul className="list-disc space-y-0.5 ps-4 pt-1 opacity-75">
          {notes.map((note) => (
            <li key={note}>{t(`settings:envelopes.fiscal.tax_notes.${note}`)}</li>
          ))}
        </ul>
      )}
    </div>
  );
}

/** What the fees are made of, per year. */
export function FeeBreakdown({
  fees,
  currency,
  horizon,
}: {
  fees: FeeEstimate;
  currency: string;
  horizon?: number;
}) {
  const { t } = useTranslation();
  const projection = horizon ? projectionFor(fees.projections, horizon) : undefined;
  const notes = fees.notes ?? [];
  return (
    <div className="space-y-1">
      {fees.fundCharges > 0 && (
        <Row label={t("settings:envelopes.fiscal.fees.fund_charges")}>
          <PrivacyAmount value={fees.fundCharges} currency={currency} />
        </Row>
      )}
      {fees.management > 0 && (
        <Row label={t("settings:envelopes.fiscal.fees.management")}>
          <PrivacyAmount value={fees.management} currency={currency} />
        </Row>
      )}
      {fees.custody > 0 && (
        <Row label={t("settings:envelopes.fiscal.fees.custody")}>
          <PrivacyAmount value={fees.custody} currency={currency} />
        </Row>
      )}
      {fees.depositFeesLastYear != null && fees.depositFeesLastYear > 0 && (
        <Row label={t("settings:envelopes.fiscal.fees.deposit_last_year")}>
          <PrivacyAmount value={fees.depositFeesLastYear} currency={currency} />
        </Row>
      )}
      {projection && (
        <Row label={t("settings:envelopes.fiscal.fees.cost_over", { years: projection.years })}>
          <PrivacyAmount value={projection.cost} currency={currency} />
        </Row>
      )}
      {(notes.length > 0 || fees.positionsUnknownCount > 0) && (
        <ul className="list-disc space-y-0.5 ps-4 pt-1 opacity-75">
          {notes.map((note) => (
            <li key={note}>{t(`settings:envelopes.fiscal.fee_notes.${note}`)}</li>
          ))}
        </ul>
      )}
    </div>
  );
}

function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex items-baseline justify-between gap-4">
      <span className="opacity-75">{label}</span>
      <span className="font-medium tabular-nums">{children}</span>
    </div>
  );
}

/** « Dans 1 an et 3 mois, l'impôt latent baisserait de 875 € » or the milestone reached. */
export function MilestoneText({
  tax,
  currency,
  className,
}: {
  tax: LatentTax;
  currency: string;
  className?: string;
}) {
  const { t } = useTranslation();
  const next = tax.nextMilestone;
  if (next) {
    const duration = seniorityDuration(t, { years: next.inYears, months: next.inMonths });
    if (next.decrease <= 0) {
      return (
        <span className={className}>
          {t("settings:envelopes.fiscal.milestone.no_change", { duration })}
        </span>
      );
    }
    return (
      <span className={className}>
        <Trans
          i18nKey="settings:envelopes.fiscal.milestone.decrease"
          values={{ duration }}
          components={{ amount: <PrivacyAmount value={next.decrease} currency={currency} /> }}
        />
      </span>
    );
  }
  return null;
}

/** The latent tax figure with its breakdown on hover, or why there is none. */
export function LatentTaxValue({
  account,
  currency,
}: {
  account: AccountFiscal;
  currency: string;
}) {
  const { t } = useTranslation();
  const tax = account.tax;
  if (!tax) return <span className="text-muted-foreground">—</span>;
  if (tax.regime === "AT_EXIT_NOT_COMPUTED") {
    return (
      <InfoTip content={t("settings:envelopes.fiscal.tax_notes.AT_EXIT_NOT_COMPUTED")}>
        <span className="text-muted-foreground">{t("settings:envelopes.fiscal.at_exit")}</span>
      </InfoTip>
    );
  }
  if (tax.regime === "NOT_APPLICABLE") {
    return <span className="text-muted-foreground">—</span>;
  }
  return (
    <InfoTip content={<TaxBreakdown tax={tax} currency={currency} />}>
      <PrivacyAmount value={tax.total} currency={currency} className="tabular-nums" />
    </InfoTip>
  );
}
