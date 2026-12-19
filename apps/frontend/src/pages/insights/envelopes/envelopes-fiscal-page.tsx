// Analyses › Enveloppes: what each envelope would cost in tax if emptied
// today, and what its fees cost per year and over time. Estimates only,
// informative words, never advice.
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Trans, useTranslation } from "react-i18next";
import { Link } from "react-router-dom";

import { Icons, PrivacyAmount, useDateFormatting } from "@wealthfolio/ui";
import { AnimatedToggleGroup } from "@wealthfolio/ui/components/ui/animated-toggle-group";
import { Card, CardContent } from "@wealthfolio/ui/components/ui/card";
import { ExternalLink } from "@wealthfolio/ui/components/ui/external-link";
import { Input } from "@wealthfolio/ui/components/ui/input";
import { Skeleton } from "@wealthfolio/ui/components/ui/skeleton";

import { envelopeTypeLabel, seniorityDuration } from "@/features/envelopes/envelope-labels";
import {
  FeeBreakdown,
  InfoTip,
  LatentTaxValue,
  MilestoneText,
} from "@/features/envelopes/fiscal-details";
import {
  groupFiscalByEnvelope,
  hasUnknownCharges,
  FEE_LINES,
  HELD_FUNDS_READ,
  NO_ENVELOPE,
  PROJECTION_HORIZONS,
  projectionFor,
  useRate,
  useRateInputText,
  type FiscalGroup,
  type ProjectionHorizon,
} from "@/features/envelopes/fiscal-format";
import type {
  AccountFiscal,
  FeeLine,
  FiscalOverview,
  Household,
} from "@/features/envelopes/fiscal-types";
import {
  useEnvelopeFiscal,
  useFiscalSettingsMutation,
  useProviderChargesRead,
} from "@/features/envelopes/use-envelope-fiscal";
import { cn } from "@/lib/utils";

export default function EnvelopesFiscalPage() {
  const { t } = useTranslation();
  const { data, isLoading, isError } = useEnvelopeFiscal();
  const [horizon, setHorizon] = useState<ProjectionHorizon>(20);
  useProviderChargesRead(hasUnknownCharges(data) ? HELD_FUNDS_READ : null);

  if (isLoading) return <PageSkeleton />;
  if (isError || !data) {
    return (
      <p className="text-muted-foreground p-6 text-sm">
        {t("settings:envelopes.fiscal.load_failed")}
      </p>
    );
  }
  const withEnvelope = data.accounts.filter((a) => a.envelopeType);
  if (withEnvelope.length === 0) {
    return (
      <Card className="mx-auto mt-6 max-w-xl border-dashed shadow-none">
        <CardContent className="space-y-3 p-6 text-center">
          <Icons.ReceiptText className="text-muted-foreground mx-auto size-8" />
          <p className="font-medium">{t("settings:envelopes.fiscal.empty_title")}</p>
          <p className="text-muted-foreground text-sm">
            {t("settings:envelopes.fiscal.empty_description")}
          </p>
          <Link to="/settings/envelopes" className="text-primary text-sm hover:underline">
            {t("settings:envelopes.fiscal.open_settings")}
          </Link>
        </CardContent>
      </Card>
    );
  }

  return (
    <div className="space-y-6 pb-8">
      <SummaryHeader overview={data} horizon={horizon} />
      <Controls overview={data} horizon={horizon} onHorizonChange={setHorizon} />
      <div className="space-y-4">
        {groupFiscalByEnvelope(data.accounts).map((group) => (
          <GroupCard key={group.key} group={group} currency={data.currency} horizon={horizon} />
        ))}
      </div>
      <div className="grid gap-4 lg:grid-cols-2">
        <FeeComparison accounts={data.accounts} currency={data.currency} />
        <HeaviestLines lines={data.feeLines.slice(0, FEE_LINES)} currency={data.currency} />
      </div>
      <Footer overview={data} />
    </div>
  );
}

function PageSkeleton() {
  return (
    <div className="space-y-4">
      <div className="grid gap-4 md:grid-cols-4">
        {[0, 1, 2, 3].map((i) => (
          <Skeleton key={i} className="h-24 w-full" />
        ))}
      </div>
      <Skeleton className="h-48 w-full" />
    </div>
  );
}

function SummaryHeader({ overview, horizon }: { overview: FiscalOverview; horizon: number }) {
  const { t } = useTranslation();
  const rate = useRate();
  const { totals, currency } = overview;
  const projection = projectionFor(totals.projections, horizon);
  const feeRate = totals.value > 0 ? (totals.yearlyFees / totals.value) * 100 : null;
  return (
    <div className="grid grid-cols-2 gap-3 md:grid-cols-4">
      <Tile
        label={t("settings:envelopes.fiscal.summary.latent_tax")}
        hint={t("settings:envelopes.fiscal.summary.latent_tax_hint")}
        value={<PrivacyAmount value={totals.latentTax} currency={currency} />}
      />
      <Tile
        label={t("settings:envelopes.fiscal.summary.net_after_tax")}
        hint={
          <Trans
            i18nKey="settings:envelopes.fiscal.summary.net_after_tax_hint"
            components={{ value: <PrivacyAmount value={totals.value} currency={currency} /> }}
          />
        }
        value={<PrivacyAmount value={totals.netAfterTax} currency={currency} />}
      />
      <Tile
        label={t("settings:envelopes.fiscal.summary.yearly_fees")}
        hint={
          feeRate != null
            ? t("settings:envelopes.fiscal.summary.yearly_fees_hint", {
                rate: rate(feeRate, 2),
              })
            : undefined
        }
        value={<PrivacyAmount value={totals.yearlyFees} currency={currency} />}
      />
      <Tile
        label={t("settings:envelopes.fiscal.summary.fee_cost", { years: horizon })}
        hint={t("settings:envelopes.fiscal.summary.fee_cost_hint", {
          rate: rate(overview.settings.assumedReturnPct),
        })}
        value={projection ? <PrivacyAmount value={projection.cost} currency={currency} /> : "—"}
        accent
      />
    </div>
  );
}

function Tile({
  label,
  hint,
  value,
  accent = false,
}: {
  label: string;
  hint?: ReactNode;
  value: ReactNode;
  accent?: boolean;
}) {
  return (
    <Card
      className={cn(
        "border-none shadow-sm transition-shadow hover:shadow-md",
        accent && "bg-primary/5 dark:bg-primary/10",
      )}
    >
      <CardContent className="space-y-1 p-4">
        <p className="text-muted-foreground text-xs">{label}</p>
        <p className="text-lg font-semibold tabular-nums md:text-xl">{value}</p>
        {hint && <p className="text-muted-foreground text-xs leading-snug">{hint}</p>}
      </CardContent>
    </Card>
  );
}

function Controls({
  overview,
  horizon,
  onHorizonChange,
}: {
  overview: FiscalOverview;
  horizon: ProjectionHorizon;
  onHorizonChange: (years: ProjectionHorizon) => void;
}) {
  const { t } = useTranslation();
  const mutation = useFiscalSettingsMutation();
  const settings = overview.settings;
  const inputText = useRateInputText();
  const savedText = inputText(settings.assumedReturnPct);
  const [draft, setDraft] = useState(savedText);
  useEffect(() => setDraft(savedText), [savedText]);
  const parsed = Number(draft.replace(",", "."));
  const invalid = draft.trim() === "" || !Number.isFinite(parsed) || parsed < -50 || parsed > 50;
  const commitReturn = () => {
    if (invalid || parsed === settings.assumedReturnPct) return;
    mutation.mutate({ ...settings, assumedReturnPct: parsed });
  };
  const setHousehold = (household: Household) => {
    if (household !== settings.household) mutation.mutate({ ...settings, household });
  };
  return (
    <div className="flex flex-wrap items-center gap-x-6 gap-y-3 text-sm">
      <label className="flex items-center gap-2">
        <span className="text-muted-foreground">
          {t("settings:envelopes.fiscal.controls.assumed_return")}
        </span>
        <Input
          inputMode="decimal"
          value={draft}
          aria-invalid={invalid}
          onChange={(e) => setDraft(e.target.value)}
          onBlur={commitReturn}
          onKeyDown={(e) => e.key === "Enter" && commitReturn()}
          className="h-8 w-16 text-end tabular-nums"
        />
        <span className="text-muted-foreground">
          {t("settings:envelopes.fiscal.controls.per_year_assumption")}
        </span>
      </label>
      <div className="flex items-center gap-2">
        <span className="text-muted-foreground">
          {t("settings:envelopes.fiscal.controls.horizon")}
        </span>
        <AnimatedToggleGroup<"10" | "20" | "30">
          size="xs"
          rounded="lg"
          items={PROJECTION_HORIZONS.map((years) => ({
            value: String(years) as "10" | "20" | "30",
            label: t("settings:envelopes.fiscal.controls.years", { years }),
          }))}
          value={String(horizon) as "10" | "20" | "30"}
          onValueChange={(value) => onHorizonChange(Number(value) as ProjectionHorizon)}
          aria-label={t("settings:envelopes.fiscal.controls.horizon")}
        />
      </div>
      <div className="flex items-center gap-2">
        <InfoTip content={t("settings:envelopes.fiscal.controls.household_hint")}>
          <span className="text-muted-foreground">
            {t("settings:envelopes.fiscal.controls.household")}
          </span>
        </InfoTip>
        <AnimatedToggleGroup<Household>
          size="xs"
          rounded="lg"
          items={[
            { value: "SINGLE", label: t("settings:envelopes.fiscal.controls.single") },
            { value: "COUPLE", label: t("settings:envelopes.fiscal.controls.couple") },
          ]}
          value={settings.household}
          onValueChange={setHousehold}
          aria-label={t("settings:envelopes.fiscal.controls.household")}
        />
      </div>
    </div>
  );
}

const ROW_GRID =
  "grid grid-cols-2 gap-x-4 gap-y-2 md:grid-cols-[minmax(0,2.2fr)_repeat(6,minmax(0,1fr))] md:items-center";

function GroupCard({
  group,
  currency,
  horizon,
}: {
  group: FiscalGroup;
  currency: string;
  horizon: number;
}) {
  const { t } = useTranslation();
  const title =
    group.key === NO_ENVELOPE
      ? t("settings:envelopes.fiscal.no_envelope")
      : envelopeTypeLabel(t, group.key);
  return (
    <Card className="border-none shadow-sm">
      <CardContent className="p-0">
        <div className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1 border-b px-4 py-3">
          <h3 className="text-sm font-semibold">{title}</h3>
          <p className="text-muted-foreground text-xs">
            <Trans
              i18nKey="settings:envelopes.fiscal.group_totals"
              components={{
                value: <PrivacyAmount value={group.value} currency={currency} />,
                tax: <PrivacyAmount value={group.latentTax} currency={currency} />,
                fees: <PrivacyAmount value={group.yearlyFees} currency={currency} />,
              }}
            />
          </p>
        </div>
        <div
          className={cn(
            ROW_GRID,
            "text-muted-foreground hidden border-b px-4 py-2 text-xs md:grid",
          )}
        >
          <span>{t("settings:envelopes.fiscal.columns.account")}</span>
          <span className="text-end">{t("settings:envelopes.fiscal.columns.value")}</span>
          <span className="text-end">{t("settings:envelopes.fiscal.columns.gain")}</span>
          <span className="text-end">{t("settings:envelopes.fiscal.columns.latent_tax")}</span>
          <span className="text-end">{t("settings:envelopes.fiscal.columns.net_after_tax")}</span>
          <span className="text-end">{t("settings:envelopes.fiscal.columns.yearly_fees")}</span>
          <span className="text-end">
            {t("settings:envelopes.fiscal.columns.fee_cost", { years: horizon })}
          </span>
        </div>
        <ul className="divide-y">
          {group.accounts.map((account) => (
            <AccountRow
              key={account.account.id}
              account={account}
              currency={currency}
              horizon={horizon}
            />
          ))}
        </ul>
      </CardContent>
    </Card>
  );
}

function AccountRow({
  account,
  currency,
  horizon,
}: {
  account: AccountFiscal;
  currency: string;
  horizon: number;
}) {
  const { t } = useTranslation();
  const rate = useRate();
  // Without an envelope, no fee is described: nothing known reads « — », not « 0 € ».
  const fees =
    account.envelopeType == null &&
    !account.fees?.yearlyTotal &&
    !account.fees?.positionsUnknownValue
      ? undefined
      : account.fees;
  const projection = projectionFor(fees?.projections, horizon);
  const notes = account.notes ?? [];
  return (
    <li className={cn(ROW_GRID, "hover:bg-muted/40 px-4 py-3 text-sm transition-colors")}>
      <div className="col-span-2 min-w-0 md:col-span-1">
        <Link
          to={`/accounts/${encodeURIComponent(account.account.id)}`}
          className="block truncate font-medium hover:underline"
        >
          {account.account.name}
        </Link>
        <div className="text-muted-foreground space-y-0.5 text-xs">
          {account.seniority && <p>{seniorityDuration(t, account.seniority)}</p>}
          {account.tax && <MilestoneText tax={account.tax} currency={currency} className="block" />}
          {notes.map((note) => (
            <p key={note}>{t(`settings:envelopes.fiscal.account_notes.${note}`)}</p>
          ))}
        </div>
      </div>
      <Cell label={t("settings:envelopes.fiscal.columns.value")}>
        {account.value != null ? <PrivacyAmount value={account.value} currency={currency} /> : "—"}
      </Cell>
      <Cell label={t("settings:envelopes.fiscal.columns.gain")}>
        {account.tax?.gain != null ? (
          <PrivacyAmount
            value={account.tax.gain}
            currency={currency}
            className={cn(account.tax.gain < 0 && "text-destructive")}
          />
        ) : (
          "—"
        )}
      </Cell>
      <Cell label={t("settings:envelopes.fiscal.columns.latent_tax")}>
        <LatentTaxValue account={account} currency={currency} />
      </Cell>
      <Cell label={t("settings:envelopes.fiscal.columns.net_after_tax")}>
        {account.netAfterTax != null ? (
          <PrivacyAmount value={account.netAfterTax} currency={currency} className="font-medium" />
        ) : (
          "—"
        )}
      </Cell>
      <Cell label={t("settings:envelopes.fiscal.columns.yearly_fees")}>
        {fees ? (
          <InfoTip content={<FeeBreakdown fees={fees} currency={currency} />}>
            <PrivacyAmount value={fees.yearlyTotal} currency={currency} />
            {fees.effectiveRatePct != null && (
              <span className="text-muted-foreground block text-xs">
                {rate(fees.effectiveRatePct, 2)}
              </span>
            )}
          </InfoTip>
        ) : (
          "—"
        )}
      </Cell>
      <Cell label={t("settings:envelopes.fiscal.columns.fee_cost", { years: horizon })}>
        {projection ? <PrivacyAmount value={projection.cost} currency={currency} /> : "—"}
      </Cell>
    </li>
  );
}

function Cell({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex min-w-0 flex-col md:items-end md:text-end">
      <span className="text-muted-foreground text-xs md:hidden">{label}</span>
      <span className="tabular-nums">{children}</span>
    </div>
  );
}

function FeeComparison({ accounts, currency }: { accounts: AccountFiscal[]; currency: string }) {
  const { t } = useTranslation();
  const rate = useRate();
  const rows = accounts
    .filter((a) => a.fees && a.fees.yearlyTotal > 0 && a.fees.effectiveRatePct != null)
    .sort((a, b) => (b.fees?.effectiveRatePct ?? 0) - (a.fees?.effectiveRatePct ?? 0));
  const max = Math.max(...rows.map((a) => a.fees?.effectiveRatePct ?? 0), 0);
  return (
    <Card className="border-none shadow-sm">
      <CardContent className="space-y-3 p-4">
        <div>
          <h3 className="text-sm font-semibold">{t("settings:envelopes.fiscal.compare.title")}</h3>
          <p className="text-muted-foreground text-xs">
            {t("settings:envelopes.fiscal.compare.description")}
          </p>
        </div>
        {rows.length === 0 ? (
          <p className="text-muted-foreground text-sm">
            {t("settings:envelopes.fiscal.compare.none")}
          </p>
        ) : (
          <ul className="space-y-2.5">
            {rows.map((account) => {
              const pct = account.fees?.effectiveRatePct ?? 0;
              return (
                <li key={account.account.id} className="group space-y-1">
                  <div className="flex items-baseline justify-between gap-3 text-sm">
                    <span className="truncate">{account.account.name}</span>
                    <span className="text-muted-foreground shrink-0 text-xs tabular-nums">
                      <Trans
                        i18nKey="settings:envelopes.fiscal.compare.row"
                        values={{ rate: rate(pct, 2) }}
                        components={{
                          amount: (
                            <PrivacyAmount
                              value={account.fees?.yearlyTotal ?? 0}
                              currency={currency}
                            />
                          ),
                        }}
                      />
                    </span>
                  </div>
                  <div className="bg-muted h-1.5 overflow-hidden rounded-full">
                    <div
                      className="bg-primary/60 group-hover:bg-primary h-full rounded-full transition-colors"
                      style={{ width: `${max > 0 ? Math.max(2, (pct / max) * 100) : 0}%` }}
                    />
                  </div>
                </li>
              );
            })}
          </ul>
        )}
      </CardContent>
    </Card>
  );
}

function HeaviestLines({ lines, currency }: { lines: FeeLine[]; currency: string }) {
  const { t } = useTranslation();
  const rate = useRate();
  return (
    <Card className="border-none shadow-sm">
      <CardContent className="space-y-3 p-4">
        <div>
          <h3 className="text-sm font-semibold">{t("settings:envelopes.fiscal.lines.title")}</h3>
          <p className="text-muted-foreground text-xs">
            {t("settings:envelopes.fiscal.lines.description")}
          </p>
        </div>
        {lines.length === 0 ? (
          <p className="text-muted-foreground text-sm">
            {t("settings:envelopes.fiscal.lines.none")}
          </p>
        ) : (
          <ul className="-mx-2 space-y-0.5">
            {lines.map((line) => (
              <li
                key={`${line.accountId}-${line.assetId}`}
                className="hover:bg-muted/40 flex items-center justify-between gap-3 rounded-md px-2 py-1.5 text-sm transition-colors"
              >
                <div className="min-w-0">
                  <Link
                    to={`/holdings/${encodeURIComponent(line.assetId)}`}
                    className="block truncate font-medium hover:underline"
                  >
                    {line.name ?? line.symbol ?? line.assetId}
                  </Link>
                  <p className="text-muted-foreground truncate text-xs">
                    {line.symbol ? `${line.symbol} · ` : ""}
                    {line.accountName}
                  </p>
                </div>
                <div className="shrink-0 text-end">
                  {line.ongoingChargesPct != null ? (
                    <>
                      <p className="tabular-nums">
                        {line.yearlyCost != null && (
                          <PrivacyAmount value={line.yearlyCost} currency={currency} />
                        )}
                        <span className="text-muted-foreground text-xs">
                          {" "}
                          {t("settings:envelopes.fiscal.lines.per_year")}
                        </span>
                      </p>
                      <p className="text-muted-foreground text-xs">
                        {rate(line.ongoingChargesPct, 2)}
                        {line.source && (
                          <span className="bg-muted ms-1.5 rounded px-1 py-px text-[10px] tracking-wide uppercase">
                            {t(`settings:envelopes.ongoing_charges.source.${line.source}`)}
                          </span>
                        )}
                      </p>
                    </>
                  ) : (
                    <Link
                      to={`/holdings/${encodeURIComponent(line.assetId)}`}
                      className="text-muted-foreground text-xs hover:underline"
                    >
                      {t("settings:envelopes.fiscal.lines.unknown")}
                    </Link>
                  )}
                </div>
              </li>
            ))}
          </ul>
        )}
      </CardContent>
    </Card>
  );
}

function Footer({ overview }: { overview: FiscalOverview }) {
  const { t } = useTranslation();
  const dates = useDateFormatting();
  const sources = useMemo(() => {
    const urls = new Set<string>();
    for (const account of overview.accounts) {
      for (const url of account.tax?.sourceUrls ?? []) urls.add(url);
    }
    return [...urls].sort();
  }, [overview.accounts]);
  const ruleDate = overview.accounts.find((a) => a.tax?.rulesEffectiveFrom)?.tax
    ?.rulesEffectiveFrom;
  const hasPer = overview.accounts.some((a) => a.envelopeType === "PER");
  return (
    <div className="text-muted-foreground space-y-2 text-xs leading-relaxed">
      <p className="text-foreground font-medium">{t("settings:envelopes.fiscal.disclaimer")}</p>
      <p>{t("settings:envelopes.fiscal.method.gain")}</p>
      <p>{t("settings:envelopes.fiscal.method.fees")}</p>
      {hasPer && <p>{t("settings:envelopes.fiscal.tax_notes.AT_EXIT_NOT_COMPUTED")}</p>}
      {ruleDate && (
        <p>
          {t("settings:envelopes.fiscal.rules_of", { date: dates.formatCalendarDate(ruleDate) })}{" "}
          <Link to="/settings/envelopes" className="hover:text-foreground underline">
            {t("settings:envelopes.fiscal.open_rules")}
          </Link>
        </p>
      )}
      {sources.length > 0 && (
        <details className="group">
          <summary className="hover:text-foreground cursor-pointer select-none">
            {t("settings:envelopes.fiscal.sources", { total: sources.length })}
          </summary>
          <ul className="mt-1 space-y-0.5 ps-4">
            {sources.map((url) => (
              <li key={url} className="truncate">
                <ExternalLink href={url} className="hover:text-foreground underline">
                  {url.replace(/^https?:\/\/(www\.)?/, "")}
                </ExternalLink>
              </li>
            ))}
          </ul>
        </details>
      )}
    </div>
  );
}
