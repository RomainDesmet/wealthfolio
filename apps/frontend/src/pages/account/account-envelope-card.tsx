import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router-dom";

import { Button, Icons, Skeleton, buttonVariants } from "@wealthfolio/ui";
import { Card, CardContent } from "@wealthfolio/ui/components/ui/card";

import { AccountFiscalSection } from "@/features/envelopes/account-fiscal-section";
import { CeilingFillView, FeesSummary, SeniorityLine } from "@/features/envelopes/envelope-details";
import { envelopeTypeLabel } from "@/features/envelopes/envelope-labels";
import { EnvelopeEditDialog } from "@/features/envelopes/envelope-edit-dialog";
import { useAccountEnvelope } from "@/features/envelopes/use-envelopes";

/** Compact « Enveloppe » card of an account: type, seniority, ceiling, fees, latent tax. */
export function AccountEnvelopeCard({ accountId, today }: { accountId: string; today: string }) {
  const { t } = useTranslation();
  const { data: overview, isLoading, isError } = useAccountEnvelope(accountId);
  const [session, setSession] = useState(0);
  const [editing, setEditing] = useState(false);
  const openEditor = () => {
    setSession((n) => n + 1);
    setEditing(true);
  };

  if (isLoading) {
    return (
      <Card className="border-none shadow-sm">
        <CardContent className="space-y-2 p-4">
          <Skeleton className="h-4 w-32" />
          <Skeleton className="h-2 w-full" />
        </CardContent>
      </Card>
    );
  }
  if (isError || !overview) return null;

  const envelope = overview.envelope;
  return (
    <>
      <Card className="border-none shadow-sm">
        <CardContent className="space-y-3 p-4">
          <div className="flex items-start justify-between gap-3">
            <div className="min-w-0">
              <p className="text-muted-foreground text-xs">{t("settings:envelopes.card.title")}</p>
              <p className="truncate text-sm font-semibold">
                {envelope
                  ? envelopeTypeLabel(t, envelope.envelopeType)
                  : t("settings:envelopes.card.none")}
              </p>
            </div>
            <div className="flex shrink-0 items-center gap-1">
              <Button
                variant="ghost"
                size="icon-xs"
                aria-label={t("settings:envelopes.card.edit")}
                onClick={openEditor}
              >
                <Icons.Pencil className="size-4" />
              </Button>
              <Link
                to="/settings/envelopes"
                aria-label={t("settings:envelopes.card.open_settings")}
                className={buttonVariants({ variant: "ghost", size: "icon-xs" })}
              >
                <Icons.ArrowUpRight className="size-4" />
              </Link>
            </div>
          </div>

          {envelope ? (
            <>
              {overview.seniority ? (
                <p className="text-sm">
                  <SeniorityLine seniority={overview.seniority} />
                </p>
              ) : (
                <p className="text-muted-foreground text-sm">
                  {t("settings:envelopes.opening_unknown")}
                </p>
              )}
              {overview.fill && <CeilingFillView fill={overview.fill} compact />}
              <FeesSummary
                fees={envelope.fees}
                currency={overview.account.currency}
                className="text-muted-foreground block text-xs"
              />
              <AccountFiscalSection accountId={accountId} />
            </>
          ) : (
            <div className="flex flex-wrap items-center justify-between gap-2">
              <p className="text-muted-foreground text-sm">
                {overview.suggestion
                  ? t(
                      overview.suggestion.confidence === "NAME"
                        ? "settings:envelopes.suggestion.from_name"
                        : "settings:envelopes.suggestion.from_type",
                      { type: envelopeTypeLabel(t, overview.suggestion.envelopeType) },
                    )
                  : t("settings:envelopes.suggestion.none")}
              </p>
              <Button size="sm" variant="outline" onClick={openEditor}>
                {overview.suggestion
                  ? t("settings:envelopes.suggestion.confirm")
                  : t("settings:envelopes.suggestion.choose")}
              </Button>
            </div>
          )}
        </CardContent>
      </Card>
      <EnvelopeEditDialog
        key={session}
        open={editing}
        overview={overview}
        today={today}
        onClose={() => setEditing(false)}
      />
    </>
  );
}
