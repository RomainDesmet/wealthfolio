// A fund's ongoing charges (frais courants, TER): the provider's figure, or
// the one entered here, which wins. They feed the fee scanner of
// Analyses › Enveloppes.
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { Button, Icons, PrivacyAmount } from "@wealthfolio/ui";
import { Card, CardContent } from "@wealthfolio/ui/components/ui/card";
import { Input } from "@wealthfolio/ui/components/ui/input";

import { useRate, useRateInputText } from "@/features/envelopes/fiscal-format";
import {
  useAssetOngoingCharges,
  useAssetOngoingChargesMutation,
  useProviderChargesRead,
} from "@/features/envelopes/use-envelope-fiscal";

export function AssetOngoingChargesCard({
  assetId,
  positionValue,
  currency,
  className,
}: {
  assetId: string;
  /** The position's value, to say what the charges cost on it per year. */
  positionValue?: number | null;
  currency: string;
  className?: string;
}) {
  const { t } = useTranslation();
  const rate = useRate();
  const inputText = useRateInputText();
  const { data: charges, isLoading } = useAssetOngoingCharges(assetId);
  const unknown = charges != null && charges.userPct == null && charges.providerPct == null;
  useProviderChargesRead(unknown ? `asset:${assetId}` : null, [assetId]);
  const mutation = useAssetOngoingChargesMutation(assetId);
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState("");

  if (isLoading || !charges) return null;
  const parsed = Number(draft.replace(",", "."));
  const invalid = draft.trim() === "" || !Number.isFinite(parsed) || parsed < 0 || parsed > 20;
  const startEditing = () => {
    setDraft(charges.effectivePct != null ? inputText(charges.effectivePct) : "");
    setEditing(true);
  };
  const save = (pct: number | null) => mutation.mutate(pct, { onSuccess: () => setEditing(false) });
  const yearlyCost =
    charges.effectivePct != null && positionValue != null && positionValue > 0
      ? (positionValue * charges.effectivePct) / 100
      : null;

  return (
    <Card className={className}>
      <CardContent className="space-y-2 p-4">
        <div className="flex items-start justify-between gap-3">
          <div className="min-w-0">
            <p className="text-muted-foreground text-xs">
              {t("settings:envelopes.ongoing_charges.title")}
            </p>
            {!editing && (
              <p className="text-sm font-semibold">
                {charges.effectivePct != null ? (
                  <>
                    {t("settings:envelopes.ongoing_charges.per_year", {
                      rate: rate(charges.effectivePct, 2),
                    })}
                    {charges.source && (
                      <span className="bg-muted text-muted-foreground ms-2 rounded px-1.5 py-px align-middle text-[10px] font-normal tracking-wide uppercase">
                        {t(`settings:envelopes.ongoing_charges.source.${charges.source}`)}
                      </span>
                    )}
                  </>
                ) : (
                  <span className="text-muted-foreground font-normal">
                    {t("settings:envelopes.ongoing_charges.unknown")}
                  </span>
                )}
              </p>
            )}
          </div>
          {!editing && (
            <Button
              variant="ghost"
              size="icon-xs"
              aria-label={t("settings:envelopes.ongoing_charges.edit")}
              onClick={startEditing}
            >
              <Icons.Pencil className="size-4" />
            </Button>
          )}
        </div>

        {editing ? (
          <form
            className="space-y-2"
            onSubmit={(e) => {
              e.preventDefault();
              if (!invalid) save(parsed);
            }}
          >
            <div className="flex items-center gap-2">
              <Input
                autoFocus
                inputMode="decimal"
                value={draft}
                aria-label={t("settings:envelopes.ongoing_charges.title")}
                aria-invalid={draft.trim() !== "" && invalid}
                onChange={(e) => setDraft(e.target.value)}
                className="h-8 w-24 text-end tabular-nums"
              />
              <span className="text-muted-foreground text-sm">
                {t("settings:envelopes.ongoing_charges.unit")}
              </span>
            </div>
            {draft.trim() !== "" && invalid && (
              <p className="text-destructive text-xs">
                {t("settings:envelopes.ongoing_charges.invalid")}
              </p>
            )}
            <div className="flex flex-wrap gap-2">
              <Button type="submit" size="sm" disabled={invalid || mutation.isPending}>
                {t("settings:envelopes.ongoing_charges.save")}
              </Button>
              <Button type="button" size="sm" variant="ghost" onClick={() => setEditing(false)}>
                {t("settings:envelopes.ongoing_charges.cancel")}
              </Button>
              {charges.userPct != null && (
                <Button
                  type="button"
                  size="sm"
                  variant="ghost"
                  disabled={mutation.isPending}
                  onClick={() => save(null)}
                >
                  {charges.providerPct != null
                    ? t("settings:envelopes.ongoing_charges.use_provider", {
                        rate: rate(charges.providerPct, 2),
                      })
                    : t("settings:envelopes.ongoing_charges.clear")}
                </Button>
              )}
            </div>
            {mutation.isError && (
              <p className="text-destructive text-xs">
                {t("settings:envelopes.ongoing_charges.save_failed")}
              </p>
            )}
          </form>
        ) : (
          <div className="text-muted-foreground space-y-0.5 text-xs">
            {yearlyCost != null && (
              <p>
                {t("settings:envelopes.ongoing_charges.cost_on_position")}{" "}
                <PrivacyAmount value={yearlyCost} currency={currency} />
              </p>
            )}
            {charges.source === "USER" && charges.providerPct != null && (
              <p>
                {t("settings:envelopes.ongoing_charges.provider_says", {
                  rate: rate(charges.providerPct, 2),
                })}
              </p>
            )}
            <p>{t("settings:envelopes.ongoing_charges.hint")}</p>
          </div>
        )}
      </CardContent>
    </Card>
  );
}
