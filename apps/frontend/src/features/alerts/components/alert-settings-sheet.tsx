import { useIsMobileViewport } from "@/hooks/use-platform";
import {
  Button,
  Icons,
  Input,
  Label,
  ScrollArea,
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
  Skeleton,
  Spinner,
  Switch,
  useNumericDraft,
} from "@wealthfolio/ui";
import { cn } from "@wealthfolio/ui/lib/utils";
import { useEffect, useId, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { useAlertSettings, useUpdateAlertSettings } from "../hooks/use-alerts";
import { DEFAULT_ALERT_SETTINGS, type AlertKind, type AlertSettings } from "../types";
import { KIND_ICONS } from "./alert-row";

interface AlertSettingsSheetProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** The base currency, shown beside the amounts. */
  currency?: string;
}

/** Which alerts show and from which thresholds; saved in the app settings. */
export function AlertSettingsSheet({ open, onOpenChange, currency }: AlertSettingsSheetProps) {
  const { t } = useTranslation("alerts");
  const isMobile = useIsMobileViewport();
  const { data: saved, isLoading } = useAlertSettings();
  const update = useUpdateAlertSettings();
  const [draft, setDraft] = useState<AlertSettings | null>(null);

  // Each opening starts from what is saved.
  useEffect(() => {
    if (open && saved) setDraft(saved);
  }, [open, saved]);

  const settings = draft ?? saved;
  const changed = Boolean(draft && saved && JSON.stringify(draft) !== JSON.stringify(saved));
  const patch = <K extends keyof AlertSettings>(key: K, value: Partial<AlertSettings[K]>) =>
    setDraft((current) => {
      const base = current ?? saved ?? DEFAULT_ALERT_SETTINGS;
      return { ...base, [key]: { ...base[key], ...value } };
    });

  return (
    <Sheet open={open} onOpenChange={onOpenChange}>
      <SheetContent
        side={isMobile ? "bottom" : "inline-end"}
        className={cn(
          "flex flex-col",
          isMobile
            ? "mx-1 h-full rounded-t-4xl [--overlay-max-height:90dvh]"
            : "w-full sm:max-w-lg",
        )}
      >
        <SheetHeader className="shrink-0 space-y-1 pb-4">
          <SheetTitle>{t("alerts:settings.title")}</SheetTitle>
          <SheetDescription>{t("alerts:settings.description")}</SheetDescription>
        </SheetHeader>

        <ScrollArea className="min-h-0 flex-1">
          {isLoading || !settings ? (
            <div className="space-y-3">
              <Skeleton className="h-20 rounded-lg" />
              <Skeleton className="h-20 rounded-lg" />
              <Skeleton className="h-20 rounded-lg" />
            </div>
          ) : (
            <div className="space-y-3 pe-3 pb-4">
              <CheckBlock
                kind="low_balance"
                enabled={settings.lowBalance.enabled}
                onEnabledChange={(enabled) => patch("lowBalance", { enabled })}
              >
                <NumberField
                  label={t("alerts:settings.low_balance.horizon")}
                  integer
                  value={settings.lowBalance.horizonDays}
                  onChange={(value) =>
                    value !== null && patch("lowBalance", { horizonDays: value })
                  }
                  suffix={t("alerts:settings.unit.days")}
                />
                <NumberField
                  label={t("alerts:settings.low_balance.threshold")}
                  hint={t("alerts:settings.low_balance.threshold_hint")}
                  value={settings.lowBalance.threshold}
                  suffix={currency}
                  allowEmpty
                  onChange={(value) => patch("lowBalance", { threshold: value })}
                />
              </CheckBlock>

              <CheckBlock
                kind="unusual_spending"
                enabled={settings.unusualSpending.enabled}
                onEnabledChange={(enabled) => patch("unusualSpending", { enabled })}
              >
                <NumberField
                  label={t("alerts:settings.unusual_spending.ratio")}
                  value={settings.unusualSpending.ratio}
                  onChange={(value) => value !== null && patch("unusualSpending", { ratio: value })}
                  suffix="×"
                />
                <NumberField
                  label={t("alerts:settings.unusual_spending.history")}
                  integer
                  value={settings.unusualSpending.minHistoryMonths}
                  onChange={(value) =>
                    value !== null && patch("unusualSpending", { minHistoryMonths: value })
                  }
                  suffix={t("alerts:settings.unit.months")}
                />
                <NumberField
                  label={t("alerts:settings.unusual_spending.min_excess")}
                  hint={t("alerts:settings.unusual_spending.min_excess_hint")}
                  value={settings.unusualSpending.minExcess}
                  suffix={currency}
                  onChange={(value) =>
                    value !== null && patch("unusualSpending", { minExcess: value })
                  }
                />
              </CheckBlock>

              <CheckBlock
                kind="large_debit"
                enabled={settings.largeDebit.enabled}
                onEnabledChange={(enabled) => patch("largeDebit", { enabled })}
              >
                <NumberField
                  label={t("alerts:settings.large_debit.multiple")}
                  value={settings.largeDebit.multiple}
                  onChange={(value) => value !== null && patch("largeDebit", { multiple: value })}
                  suffix="×"
                />
                <NumberField
                  label={t("alerts:settings.large_debit.window")}
                  integer
                  value={settings.largeDebit.windowDays}
                  onChange={(value) => value !== null && patch("largeDebit", { windowDays: value })}
                  suffix={t("alerts:settings.unit.days")}
                />
              </CheckBlock>

              <CheckBlock
                kind="goal_compromised"
                enabled={settings.goals.enabled}
                onEnabledChange={(enabled) => patch("goals", { enabled })}
              />

              <CheckBlock
                kind="envelope_nearly_full"
                enabled={settings.envelopes.enabled}
                onEnabledChange={(enabled) => patch("envelopes", { enabled })}
              >
                <NumberField
                  label={t("alerts:settings.envelope_nearly_full.percent")}
                  value={settings.envelopes.percent}
                  onChange={(value) => value !== null && patch("envelopes", { percent: value })}
                  suffix="%"
                />
              </CheckBlock>

              <CheckBlock
                kind="concentration"
                enabled={settings.concentration.enabled}
                onEnabledChange={(enabled) => patch("concentration", { enabled })}
              >
                <NumberField
                  label={t("alerts:settings.concentration.percent")}
                  value={settings.concentration.percent}
                  onChange={(value) => value !== null && patch("concentration", { percent: value })}
                  suffix="%"
                />
              </CheckBlock>

              <CheckBlock
                kind="stale_account"
                enabled={settings.staleAccounts.enabled}
                onEnabledChange={(enabled) => patch("staleAccounts", { enabled })}
              >
                <NumberField
                  label={t("alerts:settings.stale_account.days")}
                  integer
                  value={settings.staleAccounts.days}
                  onChange={(value) => value !== null && patch("staleAccounts", { days: value })}
                  suffix={t("alerts:settings.unit.days")}
                />
              </CheckBlock>
            </div>
          )}
        </ScrollArea>

        <div className="flex shrink-0 items-center justify-between gap-2 border-t pt-4">
          <Button
            variant="ghost"
            size="sm"
            onClick={() => setDraft(DEFAULT_ALERT_SETTINGS)}
            disabled={!settings}
          >
            <Icons.RotateCcw className="me-1.5 h-3.5 w-3.5" />
            {t("alerts:settings.defaults")}
          </Button>
          <Button
            size="sm"
            disabled={!changed || update.isPending}
            onClick={() =>
              draft &&
              update.mutate(draft, {
                onSuccess: (next) => {
                  setDraft(next);
                  onOpenChange(false);
                },
              })
            }
          >
            {update.isPending && <Spinner className="me-1.5 h-3.5 w-3.5" />}
            {t("alerts:settings.save")}
          </Button>
        </div>
      </SheetContent>
    </Sheet>
  );
}

function CheckBlock({
  kind,
  enabled,
  onEnabledChange,
  children,
}: {
  kind: AlertKind;
  enabled: boolean;
  onEnabledChange: (enabled: boolean) => void;
  children?: ReactNode;
}) {
  const { t } = useTranslation("alerts");
  const id = useId();
  const Icon = Icons[KIND_ICONS[kind]];
  return (
    <div
      className={cn(
        "rounded-lg border p-3 transition-colors",
        enabled ? "bg-card" : "bg-muted/30 text-muted-foreground",
      )}
    >
      <div className="flex items-start gap-3">
        <Icon className="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
        <div className="min-w-0 flex-1">
          <Label htmlFor={id} className="text-sm font-medium">
            {t(`alerts:settings.${kind}.title`)}
          </Label>
          <p className="text-muted-foreground mt-0.5 text-xs">
            {t(`alerts:settings.${kind}.description`)}
          </p>
        </div>
        <Switch id={id} size="sm" checked={enabled} onCheckedChange={onEnabledChange} />
      </div>
      {enabled && children && <div className="mt-3 grid gap-3 ps-7 sm:grid-cols-2">{children}</div>}
    </div>
  );
}

function NumberField({
  label,
  hint,
  value,
  onChange,
  suffix,
  allowEmpty,
  integer,
}: {
  label: string;
  hint?: string;
  value: number | null;
  onChange: (value: number | null) => void;
  suffix?: string;
  allowEmpty?: boolean;
  /** Days and months: whole numbers only, as the server stores them. */
  integer?: boolean;
}) {
  const id = useId();
  const draft = useNumericDraft(value ?? undefined, { maximumFractionDigits: integer ? 0 : 2 });
  const commit = () => {
    const next = draft.commit();
    if (next.status === "valid" && next.value >= 0)
      onChange(integer ? Math.round(next.value) : next.value);
    else if (next.status === "empty" && allowEmpty) onChange(null);
  };
  return (
    <div className="space-y-1">
      <Label htmlFor={id} className="text-xs font-normal">
        {label}
      </Label>
      <div className="relative">
        <Input
          id={id}
          inputMode={integer ? "numeric" : "decimal"}
          className={cn("h-8 text-sm tabular-nums", suffix && "pe-10")}
          aria-invalid={draft.result.status === "invalid"}
          {...draft.inputProps}
          onBlur={commit}
        />
        {suffix && (
          <span className="text-muted-foreground pointer-events-none absolute inset-y-0 end-3 flex items-center text-xs">
            {suffix}
          </span>
        )}
      </div>
      {hint && <p className="text-muted-foreground text-2xs leading-snug">{hint}</p>}
    </div>
  );
}
