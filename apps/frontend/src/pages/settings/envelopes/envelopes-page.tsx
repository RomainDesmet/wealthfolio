import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router-dom";
import { toast } from "sonner";

import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@wealthfolio/ui/components/ui/alert-dialog";
import { Alert, AlertDescription } from "@wealthfolio/ui/components/ui/alert";
import { Badge } from "@wealthfolio/ui/components/ui/badge";
import { cardSurfaceClassName } from "@wealthfolio/ui/components/ui/card";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@wealthfolio/ui/components/ui/dropdown-menu";
import {
  Button,
  Empty,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
  Icons,
  Separator,
  Skeleton,
  useDateFormatting,
} from "@wealthfolio/ui";

import { CeilingFillView, FeesSummary, SeniorityLine } from "@/features/envelopes/envelope-details";
import { envelopeTypeLabel } from "@/features/envelopes/envelope-labels";
import { EnvelopeEditDialog } from "@/features/envelopes/envelope-edit-dialog";
import { groupByEnvelope } from "@/features/envelopes/envelope-model";
import { useAccountEnvelopes, useEnvelopeMutations } from "@/features/envelopes/use-envelopes";
import { formatZonedDateKey } from "@/features/spending/lib/timezone";
import { useSettingsContext } from "@/lib/settings-provider";
import type { AccountEnvelopeOverview, EnvelopeType } from "@/lib/types";
import { cn } from "@/lib/utils";

import { SettingsHeader } from "../settings-header";
import { EnvelopeRulesDialog } from "./envelope-rules-dialog";

export default function EnvelopesPage() {
  const { t } = useTranslation();
  const { settings } = useSettingsContext();
  const today = formatZonedDateKey(new Date(), settings?.timezone?.trim() || undefined);
  const { data: overviews, isLoading, error } = useAccountEnvelopes();
  const { remove } = useEnvelopeMutations();

  // A fresh form on every open, even for the same account.
  const [editing, setEditing] = useState<{
    overview: AccountEnvelopeOverview;
    initialType?: EnvelopeType;
    session: number;
  } | null>(null);
  const [removing, setRemoving] = useState<AccountEnvelopeOverview | null>(null);
  const [rulesOpen, setRulesOpen] = useState(false);
  const openEditor = (overview: AccountEnvelopeOverview, initialType?: EnvelopeType) =>
    setEditing((current) => ({ overview, initialType, session: (current?.session ?? 0) + 1 }));

  const handleRemove = async () => {
    if (!removing) return;
    try {
      await remove.mutateAsync(removing.account.id);
      toast.success(t("settings:envelopes.remove.done"));
      setRemoving(null);
    } catch (e) {
      toast.error(t("settings:envelopes.remove.failed"), {
        description: e instanceof Error ? e.message : String(e),
      });
    }
  };

  const groups = groupByEnvelope(overviews ?? []);

  return (
    <>
      <div className="space-y-6">
        <SettingsHeader
          heading={t("settings:nav.items.envelopes")}
          text={t("settings:envelopes.description")}
        >
          <Button size="sm" variant="outline" onClick={() => setRulesOpen(true)}>
            <Icons.Calendar className="me-2 h-4 w-4" />
            {t("settings:envelopes.rules.open")}
          </Button>
        </SettingsHeader>
        <Separator />

        {isLoading ? (
          <div className="space-y-2">
            <Skeleton className="h-24" />
            <Skeleton className="h-24" />
          </div>
        ) : error ? (
          <Alert variant="destructive">
            <Icons.AlertTriangle className="size-4" />
            <AlertDescription>{t("settings:envelopes.load_failed")}</AlertDescription>
          </Alert>
        ) : groups.length === 0 ? (
          <Empty>
            <EmptyHeader>
              <EmptyMedia variant="icon">
                <Icons.Wallet />
              </EmptyMedia>
              <EmptyTitle>{t("settings:envelopes.empty_title")}</EmptyTitle>
              <EmptyDescription>
                <Link to="/settings/accounts" className="underline underline-offset-4">
                  {t("settings:envelopes.empty_description")}
                </Link>
              </EmptyDescription>
            </EmptyHeader>
          </Empty>
        ) : (
          <div className="space-y-8">
            {groups.map((group) => (
              <section key={group.envelopeType ?? "to-confirm"} className="space-y-3">
                <div className="space-y-0.5">
                  <h3 className="text-base font-semibold">
                    {group.envelopeType
                      ? envelopeTypeLabel(t, group.envelopeType)
                      : t("settings:envelopes.to_confirm.title")}
                    <span className="text-muted-foreground ms-2 text-sm font-normal">
                      {group.overviews.length}
                    </span>
                  </h3>
                  {!group.envelopeType && (
                    <p className="text-muted-foreground text-sm">
                      {t("settings:envelopes.to_confirm.description")}
                    </p>
                  )}
                </div>
                <div className={cn(cardSurfaceClassName, "divide-border divide-y")}>
                  {group.overviews.map((overview) =>
                    overview.envelope ? (
                      <EnvelopeRow
                        key={overview.account.id}
                        overview={overview}
                        onEdit={() => openEditor(overview)}
                        onRemove={() => setRemoving(overview)}
                      />
                    ) : (
                      <ToConfirmRow
                        key={overview.account.id}
                        overview={overview}
                        onConfirm={(type) => openEditor(overview, type)}
                      />
                    ),
                  )}
                </div>
              </section>
            ))}
            <p className="text-muted-foreground text-xs">{t("settings:envelopes.informative")}</p>
          </div>
        )}
      </div>

      <EnvelopeEditDialog
        key={editing?.session}
        open={editing !== null}
        overview={editing?.overview ?? null}
        initialType={editing?.initialType}
        today={today}
        onClose={() => setEditing(null)}
      />

      <EnvelopeRulesDialog open={rulesOpen} today={today} onClose={() => setRulesOpen(false)} />

      <AlertDialog open={removing !== null} onOpenChange={(value) => !value && setRemoving(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>
              {t("settings:envelopes.remove.title", { account: removing?.account.name ?? "" })}
            </AlertDialogTitle>
            <AlertDialogDescription>
              {t("settings:envelopes.remove.description")}
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel disabled={remove.isPending}>{t("common:cancel")}</AlertDialogCancel>
            <AlertDialogAction
              variant="destructive"
              disabled={remove.isPending}
              onClick={() => void handleRemove()}
            >
              {t("settings:envelopes.remove.confirm")}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}

function AccountName({ overview }: { overview: AccountEnvelopeOverview }) {
  const { t } = useTranslation();
  return (
    <span className="flex min-w-0 flex-wrap items-center gap-2">
      <Link
        to={`/accounts/${overview.account.id}`}
        className="truncate font-semibold hover:underline"
      >
        {overview.account.name}
      </Link>
      {!overview.account.isActive && (
        <Badge variant="warning-subtle">
          <Icons.EyeOff className="me-1 h-3 w-3" />
          {t("settings:accounts.badge_hidden")}
        </Badge>
      )}
    </span>
  );
}

function EnvelopeRow({
  overview,
  onEdit,
  onRemove,
}: {
  overview: AccountEnvelopeOverview;
  onEdit: () => void;
  onRemove: () => void;
}) {
  const { t } = useTranslation();
  const dates = useDateFormatting();
  const envelope = overview.envelope!;
  return (
    <div className="space-y-3 p-4">
      <div className="flex items-start justify-between gap-3">
        <div className="grid min-w-0 gap-1">
          <AccountName overview={overview} />
          <p className="text-muted-foreground text-sm">
            {envelope.openingDate
              ? t("settings:envelopes.opened_on", {
                  date: dates.formatCalendarDate(envelope.openingDate),
                })
              : t("settings:envelopes.opening_unknown")}
            {envelope.firstDepositDate && (
              <>
                {" · "}
                {t("settings:envelopes.first_deposit_on", {
                  date: dates.formatCalendarDate(envelope.firstDepositDate),
                })}
              </>
            )}
            {envelope.holder && (
              <>
                {" · "}
                {envelope.holder}
              </>
            )}
          </p>
          {overview.seniority && (
            <p className="text-sm">
              <SeniorityLine seniority={overview.seniority} />
            </p>
          )}
          <FeesSummary
            fees={envelope.fees}
            currency={overview.account.currency}
            className="text-muted-foreground text-sm"
          />
        </div>
        <DropdownMenu>
          <DropdownMenuTrigger
            render={<Button variant="ghost" size="icon-xs" />}
            aria-label={t("settings:envelopes.operations", { account: overview.account.name })}
          >
            <Icons.MoreVertical className="h-4 w-4" />
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end">
            <DropdownMenuItem onClick={onEdit}>{t("common:edit")}</DropdownMenuItem>
            <DropdownMenuSeparator />
            <DropdownMenuItem
              className="text-destructive focus:text-destructive flex cursor-pointer items-center"
              onClick={onRemove}
            >
              {t("settings:envelopes.remove.action")}
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      </div>
      {overview.fill && <CeilingFillView fill={overview.fill} />}
    </div>
  );
}

function ToConfirmRow({
  overview,
  onConfirm,
}: {
  overview: AccountEnvelopeOverview;
  onConfirm: (type?: EnvelopeType) => void;
}) {
  const { t } = useTranslation();
  const suggestion = overview.suggestion;
  return (
    <div className="flex flex-wrap items-center justify-between gap-3 p-4">
      <div className="grid min-w-0 gap-1">
        <AccountName overview={overview} />
        <p className="text-muted-foreground text-sm">
          {suggestion
            ? t(
                suggestion.confidence === "NAME"
                  ? "settings:envelopes.suggestion.from_name"
                  : "settings:envelopes.suggestion.from_type",
                { type: envelopeTypeLabel(t, suggestion.envelopeType) },
              )
            : t("settings:envelopes.suggestion.none")}
        </p>
      </div>
      <div className="flex gap-2">
        {suggestion ? (
          <Button size="sm" onClick={() => onConfirm(suggestion.envelopeType)}>
            {t("settings:envelopes.suggestion.confirm")}
          </Button>
        ) : (
          <Button size="sm" variant="outline" onClick={() => onConfirm()}>
            {t("settings:envelopes.suggestion.choose")}
          </Button>
        )}
      </div>
    </div>
  );
}
