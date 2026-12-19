import { useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";

import {
  Button,
  DatePickerInput,
  Icons,
  ResponsiveSelect,
  useNumberFormatting,
  type ResponsiveSelectOption,
} from "@wealthfolio/ui";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@wealthfolio/ui/components/ui/dialog";
import { Input } from "@wealthfolio/ui/components/ui/input";
import { Label } from "@wealthfolio/ui/components/ui/label";

import {
  ENVELOPE_TYPES,
  type AccountEnvelopeOverview,
  type EnvelopeFacts,
  type EnvelopeType,
} from "@/lib/types";

import { envelopeTypeLabel } from "./envelope-labels";
import {
  FEE_KEYS,
  factsOf,
  isPercentFee,
  toDateKey,
  usesFirstDepositDate,
  type FeeKey,
} from "./envelope-model";
import { useEnvelopeMutations } from "./use-envelopes";

/** Matches the backend limit on the holder's name. */
const HOLDER_MAX_LENGTH = 60;

interface Draft {
  envelopeType: EnvelopeType;
  openingDate: string;
  firstDepositDate: string;
  holder: string;
  fees: Record<FeeKey, string>;
  baselineAmount: string;
  baselineAsOf: string;
}

function draftOf(
  overview: AccountEnvelopeOverview,
  fallbackType: EnvelopeType,
  formatNumber: (value: number) => string,
): Draft {
  const facts: EnvelopeFacts | null = overview.envelope ? factsOf(overview.envelope) : null;
  const text = (value: number | null | undefined) => (value == null ? "" : formatNumber(value));
  return {
    envelopeType: facts?.envelopeType ?? fallbackType,
    openingDate: facts?.openingDate ?? "",
    firstDepositDate: facts?.firstDepositDate ?? "",
    holder: facts?.holder ?? "",
    fees: Object.fromEntries(FEE_KEYS.map((key) => [key, text(facts?.fees[key])])) as Record<
      FeeKey,
      string
    >,
    baselineAmount: text(facts?.depositsBaseline?.amount),
    baselineAsOf: facts?.depositsBaseline?.asOf ?? "",
  };
}

interface EnvelopeEditDialogProps {
  open: boolean;
  overview: AccountEnvelopeOverview | null;
  /** The type to start from for an account without an envelope (its suggestion). */
  initialType?: EnvelopeType;
  today: string;
  onClose: () => void;
}

/** Confirm or edit the envelope of one account. */
export function EnvelopeEditDialog({
  open,
  overview,
  initialType,
  today,
  onClose,
}: EnvelopeEditDialogProps) {
  const { t } = useTranslation();
  if (!overview) return null;
  return (
    <Dialog open={open} onOpenChange={(value) => !value && onClose()}>
      <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>
            {overview.envelope
              ? t("settings:envelopes.dialog.title_edit")
              : t("settings:envelopes.dialog.title_new")}
          </DialogTitle>
          <DialogDescription>{overview.account.name}</DialogDescription>
        </DialogHeader>
        <EnvelopeForm
          key={overview.account.id}
          overview={overview}
          initialType={initialType ?? overview.suggestion?.envelopeType ?? "OTHER"}
          today={today}
          onDone={onClose}
        />
      </DialogContent>
    </Dialog>
  );
}

function EnvelopeForm({
  overview,
  initialType,
  today,
  onDone,
}: {
  overview: AccountEnvelopeOverview;
  initialType: EnvelopeType;
  today: string;
  onDone: () => void;
}) {
  const { t } = useTranslation();
  const numbers = useNumberFormatting();
  const { save } = useEnvelopeMutations();
  const [draft, setDraft] = useState<Draft>(() =>
    draftOf(overview, initialType, (value) =>
      numbers.formatDecimal(value, { maximumFractionDigits: 4, useGrouping: false }),
    ),
  );
  const set = <K extends keyof Draft>(key: K, value: Draft[K]) =>
    setDraft((current) => ({ ...current, [key]: value }));
  const currency = overview.account.currency;

  const typeOptions: ResponsiveSelectOption[] = ENVELOPE_TYPES.map((value) => ({
    value,
    label: envelopeTypeLabel(t, value),
  }));

  // Numbers as the user's locale writes them; blank is "not entered".
  const parse = (text: string) => (text.trim() === "" ? null : numbers.parseNumber(text.trim()));
  const errors: Partial<Record<string, string>> = {};
  for (const key of FEE_KEYS) {
    const value = parse(draft.fees[key]);
    if (value === undefined || (value != null && value < 0)) {
      errors[key] = t("settings:envelopes.dialog.invalid_number");
    } else if (value != null && isPercentFee(key) && value > 100) {
      errors[key] = t("settings:envelopes.dialog.invalid_rate");
    }
  }
  const baselineAmount = parse(draft.baselineAmount);
  if (baselineAmount === undefined || (baselineAmount != null && baselineAmount < 0)) {
    errors.baselineAmount = t("settings:envelopes.dialog.invalid_number");
  }
  if ((baselineAmount != null) !== (draft.baselineAsOf !== "")) {
    errors.baselineAsOf = t("settings:envelopes.dialog.baseline_both");
  }
  for (const key of ["openingDate", "firstDepositDate", "baselineAsOf"] as const) {
    if (draft[key] && draft[key] > today) errors[key] = t("settings:envelopes.dialog.future_date");
  }
  const showFirstDeposit = usesFirstDepositDate(draft.envelopeType);
  if (
    showFirstDeposit &&
    draft.firstDepositDate &&
    draft.openingDate &&
    draft.firstDepositDate < draft.openingDate
  ) {
    errors.firstDepositDate = t("settings:envelopes.dialog.first_before_opening");
  }
  if (draft.baselineAsOf && draft.openingDate && draft.baselineAsOf < draft.openingDate) {
    errors.baselineAsOf = t("settings:envelopes.dialog.baseline_before_opening");
  }
  const canSave = Object.keys(errors).length === 0;

  const submit = async () => {
    if (!canSave) return;
    const fees = Object.fromEntries(
      FEE_KEYS.map((key) => [key, parse(draft.fees[key]) ?? null]),
    ) as EnvelopeFacts["fees"];
    const facts: EnvelopeFacts = {
      envelopeType: draft.envelopeType,
      openingDate: draft.openingDate || null,
      firstDepositDate: showFirstDeposit ? draft.firstDepositDate || null : null,
      holder: draft.holder.trim() || null,
      fees,
      depositsBaseline:
        baselineAmount != null && draft.baselineAsOf
          ? { amount: baselineAmount, asOf: draft.baselineAsOf }
          : null,
    };
    try {
      await save.mutateAsync({ accountId: overview.account.id, facts });
      toast.success(t("settings:envelopes.dialog.saved"));
      onDone();
    } catch (error) {
      toast.error(t("settings:envelopes.dialog.save_failed"), {
        description: error instanceof Error ? error.message : String(error),
      });
    }
  };

  const dateField = (
    key: "openingDate" | "firstDepositDate" | "baselineAsOf",
    label: string,
    hint?: string,
  ) => (
    <div className="space-y-1">
      <Label>{label}</Label>
      <div className="flex items-center gap-2">
        <DatePickerInput
          className="flex-1"
          value={draft[key] || undefined}
          onChange={(date) => set(key, date ? toDateKey(date) : "")}
        />
        {draft[key] && (
          <Button
            variant="ghost"
            size="icon-xs"
            aria-label={t("settings:envelopes.dialog.clear_date", { field: label })}
            onClick={() => set(key, "")}
          >
            <Icons.Close className="size-4" />
          </Button>
        )}
      </div>
      {errors[key] ? (
        <p className="text-destructive text-xs">{errors[key]}</p>
      ) : (
        hint && <p className="text-muted-foreground text-xs">{hint}</p>
      )}
    </div>
  );

  // Bottom-aligned, so a label on two lines keeps the inputs of a row level.
  const numberField = (key: FeeKey, label: string) => (
    <div className="flex flex-col justify-end gap-1">
      <Label htmlFor={`envelope-${key}`}>{label}</Label>
      <Input
        id={`envelope-${key}`}
        inputMode="decimal"
        value={draft.fees[key]}
        onChange={(e) => set("fees", { ...draft.fees, [key]: e.target.value })}
        aria-invalid={!!errors[key]}
      />
      {errors[key] && <p className="text-destructive text-xs">{errors[key]}</p>}
    </div>
  );

  return (
    <>
      <div className="space-y-5 py-2">
        <div className="space-y-1">
          <Label htmlFor="envelope-type">{t("settings:envelopes.dialog.type")}</Label>
          <ResponsiveSelect
            id="envelope-type"
            value={draft.envelopeType}
            onValueChange={(value) => set("envelopeType", value as EnvelopeType)}
            options={typeOptions}
            sheetTitle={t("settings:envelopes.dialog.type")}
          />
          {!overview.envelope && overview.suggestion && (
            <p className="text-muted-foreground text-xs">
              {t(
                overview.suggestion.confidence === "NAME"
                  ? "settings:envelopes.suggestion.from_name"
                  : "settings:envelopes.suggestion.from_type",
                { type: envelopeTypeLabel(t, overview.suggestion.envelopeType) },
              )}
            </p>
          )}
        </div>

        {dateField(
          "openingDate",
          t("settings:envelopes.dialog.opening_date"),
          t("settings:envelopes.dialog.opening_date_hint"),
        )}
        {showFirstDeposit &&
          dateField(
            "firstDepositDate",
            t("settings:envelopes.dialog.first_deposit_date"),
            t("settings:envelopes.dialog.first_deposit_date_hint"),
          )}

        <div className="space-y-1">
          <Label htmlFor="envelope-holder">{t("settings:envelopes.dialog.holder")}</Label>
          <Input
            id="envelope-holder"
            value={draft.holder}
            maxLength={HOLDER_MAX_LENGTH}
            onChange={(e) => set("holder", e.target.value)}
          />
          <p className="text-muted-foreground text-xs">
            {t("settings:envelopes.dialog.holder_hint")}
          </p>
        </div>

        <fieldset className="space-y-3">
          <legend className="text-sm font-medium">
            {t("settings:envelopes.dialog.fees_title")}
          </legend>
          <div className="grid gap-3 sm:grid-cols-2">
            {numberField("managementFeePct", t("settings:envelopes.dialog.managementFeePct"))}
            {numberField("depositFeePct", t("settings:envelopes.dialog.depositFeePct"))}
            {numberField("custodyFeePct", t("settings:envelopes.dialog.custodyFeePct"))}
            {numberField(
              "custodyFeeAmount",
              t("settings:envelopes.dialog.custodyFeeAmount", { currency }),
            )}
            {numberField("arbitrationFeePct", t("settings:envelopes.dialog.arbitrationFeePct"))}
            {numberField(
              "arbitrationFeeAmount",
              t("settings:envelopes.dialog.arbitrationFeeAmount", { currency }),
            )}
          </div>
        </fieldset>

        <fieldset className="space-y-3">
          <legend className="text-sm font-medium">
            {t("settings:envelopes.dialog.baseline_title")}
          </legend>
          <p className="text-muted-foreground text-xs">
            {t("settings:envelopes.dialog.baseline_hint")}
          </p>
          <div className="grid gap-3 sm:grid-cols-2">
            <div className="space-y-1">
              <Label htmlFor="envelope-baseline-amount">
                {t("settings:envelopes.dialog.baseline_amount")}
              </Label>
              <Input
                id="envelope-baseline-amount"
                inputMode="decimal"
                value={draft.baselineAmount}
                onChange={(e) => set("baselineAmount", e.target.value)}
                aria-invalid={!!errors.baselineAmount}
              />
              {errors.baselineAmount && (
                <p className="text-destructive text-xs">{errors.baselineAmount}</p>
              )}
            </div>
            {dateField("baselineAsOf", t("settings:envelopes.dialog.baseline_as_of"))}
          </div>
        </fieldset>
      </div>

      <DialogFooter>
        <Button variant="outline" onClick={onDone}>
          {t("common:cancel")}
        </Button>
        <Button onClick={() => void submit()} disabled={!canSave || save.isPending}>
          {save.isPending
            ? t("settings:envelopes.dialog.saving")
            : overview.envelope
              ? t("common:save")
              : t("settings:envelopes.dialog.confirm")}
        </Button>
      </DialogFooter>
    </>
  );
}
