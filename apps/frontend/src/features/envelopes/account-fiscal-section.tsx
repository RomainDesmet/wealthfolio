// « Fiscalité et frais » of one account, inside its « Enveloppe » card.
import { useTranslation } from "react-i18next";
import { Link } from "react-router-dom";

import { PrivacyAmount } from "@wealthfolio/ui";

import { FeeBreakdown, InfoTip, LatentTaxValue, MilestoneText } from "./fiscal-details";
import { hasUnknownCharges, HELD_FUNDS_READ, projectionFor, useRate } from "./fiscal-format";
import { useEnvelopeFiscal, useProviderChargesRead } from "./use-envelope-fiscal";

const CARD_HORIZON = 20;

export function AccountFiscalSection({ accountId }: { accountId: string }) {
  const { t } = useTranslation();
  const rate = useRate();
  const { data } = useEnvelopeFiscal();
  useProviderChargesRead(hasUnknownCharges(data) ? HELD_FUNDS_READ : null);
  const account = data?.accounts.find((a) => a.account.id === accountId);
  if (!data || account?.value == null) return null;
  const currency = data.currency;
  const fees = account.fees;
  const projection = projectionFor(fees?.projections, CARD_HORIZON);
  const notes = account.notes ?? [];
  return (
    <div className="space-y-2 border-t pt-3">
      <div className="flex items-baseline justify-between gap-2">
        <p className="text-muted-foreground text-xs">{t("settings:envelopes.fiscal.card.title")}</p>
        <Link
          to="/insights?tab=envelopes"
          className="text-muted-foreground hover:text-foreground text-xs hover:underline"
        >
          {t("settings:envelopes.fiscal.card.open_tab")}
        </Link>
      </div>
      <dl className="grid grid-cols-3 gap-2 text-sm">
        <div className="min-w-0">
          <dt className="text-muted-foreground text-xs">
            {t("settings:envelopes.fiscal.columns.value")}
          </dt>
          <dd className="truncate tabular-nums">
            <PrivacyAmount value={account.value} currency={currency} />
          </dd>
        </div>
        <div className="min-w-0">
          <dt className="text-muted-foreground text-xs">
            {t("settings:envelopes.fiscal.columns.latent_tax")}
          </dt>
          <dd className="truncate">
            <LatentTaxValue account={account} currency={currency} />
          </dd>
        </div>
        <div className="min-w-0">
          <dt className="text-muted-foreground text-xs">
            {t("settings:envelopes.fiscal.columns.net_after_tax")}
          </dt>
          <dd className="truncate font-medium tabular-nums">
            {account.netAfterTax != null ? (
              <PrivacyAmount value={account.netAfterTax} currency={currency} />
            ) : (
              "—"
            )}
          </dd>
        </div>
      </dl>
      {account.tax && (
        <MilestoneText tax={account.tax} currency={currency} className="block text-xs" />
      )}
      {fees && (
        <p className="text-muted-foreground text-xs">
          <InfoTip
            content={<FeeBreakdown fees={fees} currency={currency} horizon={CARD_HORIZON} />}
          >
            {t("settings:envelopes.fiscal.card.fees")}{" "}
            <PrivacyAmount value={fees.yearlyTotal} currency={currency} />
            {fees.effectiveRatePct != null && ` (${rate(fees.effectiveRatePct, 2)})`}
          </InfoTip>
          {projection && projection.cost > 0 && (
            <>
              {" · "}
              {t("settings:envelopes.fiscal.card.fee_cost", { years: CARD_HORIZON })}{" "}
              <PrivacyAmount value={projection.cost} currency={currency} />
            </>
          )}
        </p>
      )}
      {notes.map((note) => (
        <p key={note} className="text-muted-foreground text-xs">
          {t(`settings:envelopes.fiscal.account_notes.${note}`)}
        </p>
      ))}
      <p className="text-muted-foreground/80 text-[11px]">
        {t("settings:envelopes.fiscal.disclaimer")}
      </p>
    </div>
  );
}
