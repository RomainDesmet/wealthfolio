import { useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";

import {
  Badge,
  Button,
  DatePickerInput,
  Icons,
  ResponsiveSelect,
  Skeleton,
  useDateFormatting,
  useNumberFormatting,
} from "@wealthfolio/ui";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@wealthfolio/ui/components/ui/dialog";
import { ExternalLink } from "@wealthfolio/ui/components/ui/external-link";
import { Input } from "@wealthfolio/ui/components/ui/input";
import { Label } from "@wealthfolio/ui/components/ui/label";

import { envelopeTypeLabel } from "@/features/envelopes/envelope-labels";
import {
  allowedRuleKinds,
  isPercentRule,
  RULED_ENVELOPE_TYPES,
  ruleUnit,
  ruleVersions,
  toDateKey,
  versionInForce,
  type RuleVersion,
} from "@/features/envelopes/envelope-model";
import { useEnvelopeRuleMutations, useEnvelopeRules } from "@/features/envelopes/use-envelopes";
import type { EnvelopeRuleKind, EnvelopeType } from "@/lib/types";

interface RuleDraft {
  envelopeType: EnvelopeType;
  kind: EnvelopeRuleKind;
  value: string;
  sourceUrl: string;
}

interface VersionDraft {
  effectiveFrom: string;
  rules: RuleDraft[];
  /** A date that is not stored yet. */
  isNew: boolean;
}

/** « Règles de l'année »: the dated ceilings and milestones, editable by date. */
export function EnvelopeRulesDialog({
  open,
  today,
  onClose,
}: {
  open: boolean;
  today: string;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const { data: rules, isLoading } = useEnvelopeRules();
  return (
    <Dialog open={open} onOpenChange={(value) => !value && onClose()}>
      <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>{t("settings:envelopes.rules.title")}</DialogTitle>
          <DialogDescription>{t("settings:envelopes.rules.description")}</DialogDescription>
        </DialogHeader>
        {isLoading || !rules ? (
          <Skeleton className="h-48" />
        ) : (
          <RulesEditor
            key={rules.map((r) => `${r.effectiveFrom}${r.envelopeType}${r.kind}${r.value}`).join()}
            versions={ruleVersions(rules)}
            today={today}
            onClose={onClose}
          />
        )}
      </DialogContent>
    </Dialog>
  );
}

function RulesEditor({
  versions,
  today,
  onClose,
}: {
  versions: RuleVersion[];
  today: string;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const numbers = useNumberFormatting();
  const dates = useDateFormatting();
  const { save, remove } = useEnvelopeRuleMutations();
  const inForce = versionInForce(versions, today);

  const toDraft = (version: RuleVersion, isNew = false): VersionDraft => ({
    effectiveFrom: version.effectiveFrom,
    isNew,
    rules: version.rules.map((rule) => ({
      envelopeType: rule.envelopeType,
      kind: rule.kind,
      value: numbers.formatDecimal(rule.value, { useGrouping: false, maximumFractionDigits: 2 }),
      sourceUrl: rule.sourceUrl ?? "",
    })),
  });
  const [draft, setDraft] = useState<VersionDraft | null>(() =>
    inForce ? toDraft(inForce) : null,
  );
  const [newType, setNewType] = useState<EnvelopeType>("LIVRET_A");
  const [newKind, setNewKind] = useState<EnvelopeRuleKind>("BALANCE_CEILING");

  if (!draft) return null;

  const setRule = (index: number, patch: Partial<RuleDraft>) =>
    setDraft({
      ...draft,
      rules: draft.rules.map((rule, i) => (i === index ? { ...rule, ...patch } : rule)),
    });

  const parsed = draft.rules.map((rule) => numbers.parseNumber(rule.value.trim()));
  const errors = draft.rules.map((rule, i) => {
    const value = parsed[i];
    if (isPercentRule(rule.kind)) {
      if (value == null || value < 0 || value > 100) {
        return t("settings:envelopes.rules.invalid_rate");
      }
    } else if (value == null || value <= 0) {
      return t("settings:envelopes.rules.invalid_value");
    }
    if (rule.kind === "MILESTONE_YEARS" && (!Number.isInteger(value) || value > 99)) {
      return t("settings:envelopes.rules.invalid_years");
    }
    if (rule.sourceUrl.trim() && !/^https?:\/\//.test(rule.sourceUrl.trim())) {
      return t("settings:envelopes.rules.invalid_url");
    }
    return null;
  });
  const duplicate = (type: EnvelopeType, kind: EnvelopeRuleKind) =>
    draft.rules.some((rule) => rule.envelopeType === type && rule.kind === kind);
  const canSave = draft.rules.length > 0 && errors.every((e) => e == null) && !!draft.effectiveFrom;

  const submit = async () => {
    try {
      await save.mutateAsync({
        effectiveFrom: draft.effectiveFrom,
        rules: draft.rules.map((rule, i) => ({
          envelopeType: rule.envelopeType,
          kind: rule.kind,
          value: parsed[i]!,
          sourceUrl: rule.sourceUrl.trim() || null,
        })),
      });
      toast.success(t("settings:envelopes.rules.saved"));
    } catch (e) {
      toast.error(t("settings:envelopes.rules.save_failed"), {
        description: e instanceof Error ? e.message : String(e),
      });
    }
  };

  const deleteVersion = async () => {
    try {
      await remove.mutateAsync(draft.effectiveFrom);
      toast.success(t("settings:envelopes.rules.deleted"));
    } catch (e) {
      toast.error(t("settings:envelopes.rules.delete_failed"), {
        description: e instanceof Error ? e.message : String(e),
      });
    }
  };

  const dateOptions = versions.map((version) => ({
    value: version.effectiveFrom,
    label: dates.formatCalendarDate(version.effectiveFrom),
  }));

  return (
    <>
      <div className="space-y-4 py-2">
        <div className="flex flex-wrap items-end gap-3">
          <div className="min-w-48 flex-1 space-y-1">
            <Label htmlFor="envelope-rules-date">
              {t("settings:envelopes.rules.effective_from")}
            </Label>
            {draft.isNew ? (
              <DatePickerInput
                value={draft.effectiveFrom || undefined}
                onChange={(date) =>
                  setDraft({ ...draft, effectiveFrom: date ? toDateKey(date) : "" })
                }
              />
            ) : (
              <ResponsiveSelect
                id="envelope-rules-date"
                value={draft.effectiveFrom}
                onValueChange={(value) => {
                  const version = versions.find((v) => v.effectiveFrom === value);
                  if (version) setDraft(toDraft(version));
                }}
                options={dateOptions}
                sheetTitle={t("settings:envelopes.rules.effective_from")}
              />
            )}
          </div>
          {!draft.isNew && draft.effectiveFrom === inForce?.effectiveFrom && (
            <Badge variant="secondary">{t("settings:envelopes.rules.in_force")}</Badge>
          )}
          {draft.isNew ? (
            <Button variant="ghost" size="sm" onClick={() => inForce && setDraft(toDraft(inForce))}>
              {t("common:cancel")}
            </Button>
          ) : (
            <Button
              variant="outline"
              size="sm"
              onClick={() => setDraft({ ...draft, effectiveFrom: "", isNew: true })}
            >
              <Icons.Plus className="me-2 h-4 w-4" />
              {t("settings:envelopes.rules.new_date")}
            </Button>
          )}
        </div>
        {draft.isNew && (
          <p className="text-muted-foreground text-xs">
            {t("settings:envelopes.rules.new_date_hint")}
          </p>
        )}

        <ul className="divide-border divide-y rounded-md border">
          {draft.rules.map((rule, index) => (
            <li key={`${rule.envelopeType}-${rule.kind}`} className="space-y-2 p-3">
              <div className="flex items-start justify-between gap-2">
                <div className="min-w-0">
                  <p className="text-sm font-medium">{envelopeTypeLabel(t, rule.envelopeType)}</p>
                  <p className="text-muted-foreground text-xs">
                    {t(`settings:envelopes.rules.kinds.${rule.kind}`)}
                  </p>
                </div>
                <Button
                  variant="ghost"
                  size="icon-xs"
                  aria-label={t("settings:envelopes.rules.remove_rule")}
                  onClick={() =>
                    setDraft({ ...draft, rules: draft.rules.filter((_, i) => i !== index) })
                  }
                >
                  <Icons.Close className="size-4" />
                </Button>
              </div>
              <div className="grid gap-2 sm:grid-cols-[10rem_1fr]">
                <div className="flex items-center gap-2">
                  <Input
                    aria-label={t("settings:envelopes.rules.value")}
                    inputMode="decimal"
                    value={rule.value}
                    onChange={(e) => setRule(index, { value: e.target.value })}
                    aria-invalid={errors[index] != null}
                  />
                  <span className="text-muted-foreground shrink-0 text-xs">
                    {ruleUnit(rule.kind) === "YEARS"
                      ? t("settings:envelopes.rules.years_unit")
                      : ruleUnit(rule.kind) === "PERCENT"
                        ? "%"
                        : "EUR"}
                  </span>
                </div>
                <div className="flex items-center gap-2">
                  <Input
                    aria-label={t("settings:envelopes.rules.source")}
                    placeholder={t("settings:envelopes.rules.source_placeholder")}
                    value={rule.sourceUrl}
                    onChange={(e) => setRule(index, { sourceUrl: e.target.value })}
                  />
                  {/^https?:\/\//.test(rule.sourceUrl.trim()) && (
                    <ExternalLink
                      href={rule.sourceUrl.trim()}
                      target="_blank"
                      rel="noreferrer"
                      aria-label={t("settings:envelopes.fill.source")}
                      className="text-muted-foreground hover:text-foreground shrink-0"
                    >
                      <Icons.ExternalLink className="size-4" />
                    </ExternalLink>
                  )}
                </div>
              </div>
              {errors[index] && <p className="text-destructive text-xs">{errors[index]}</p>}
            </li>
          ))}
        </ul>

        <div className="flex flex-wrap items-end gap-2">
          <div className="min-w-40 flex-1 space-y-1">
            <Label>{t("settings:envelopes.rules.add_type")}</Label>
            <ResponsiveSelect
              value={newType}
              onValueChange={(value) => {
                const type = value as EnvelopeType;
                setNewType(type);
                if (!allowedRuleKinds(type).includes(newKind)) {
                  const [first] = allowedRuleKinds(type);
                  if (first) setNewKind(first);
                }
              }}
              options={RULED_ENVELOPE_TYPES.map((value) => ({
                value,
                label: envelopeTypeLabel(t, value),
              }))}
              sheetTitle={t("settings:envelopes.rules.add_type")}
            />
          </div>
          <div className="min-w-40 flex-1 space-y-1">
            <Label>{t("settings:envelopes.rules.add_kind")}</Label>
            <ResponsiveSelect
              value={newKind}
              onValueChange={(value) => setNewKind(value as EnvelopeRuleKind)}
              options={allowedRuleKinds(newType).map((value) => ({
                value,
                label: t(`settings:envelopes.rules.kinds.${value}`),
              }))}
              sheetTitle={t("settings:envelopes.rules.add_kind")}
            />
          </div>
          <Button
            variant="outline"
            size="sm"
            disabled={duplicate(newType, newKind)}
            onClick={() =>
              setDraft({
                ...draft,
                rules: [
                  ...draft.rules,
                  { envelopeType: newType, kind: newKind, value: "", sourceUrl: "" },
                ],
              })
            }
          >
            <Icons.Plus className="me-2 h-4 w-4" />
            {t("settings:envelopes.rules.add_rule")}
          </Button>
        </div>
      </div>

      <DialogFooter className="gap-2 sm:justify-between">
        {!draft.isNew && versions.length > 1 ? (
          <Button
            variant="ghost"
            className="text-destructive"
            disabled={remove.isPending}
            onClick={() => void deleteVersion()}
          >
            <Icons.Trash className="me-2 h-4 w-4" />
            {t("settings:envelopes.rules.delete_date")}
          </Button>
        ) : (
          <span />
        )}
        <div className="flex gap-2">
          <Button variant="outline" onClick={onClose}>
            {t("common:close")}
          </Button>
          <Button onClick={() => void submit()} disabled={!canSave || save.isPending}>
            {t("common:save")}
          </Button>
        </div>
      </DialogFooter>
    </>
  );
}
