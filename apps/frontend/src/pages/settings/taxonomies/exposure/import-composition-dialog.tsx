import { useReplaceAssetTaxonomyAssignments, useTaxonomy } from "@/hooks/use-taxonomies";
import {
  compositionAssignments,
  compositionCategoryId,
  COMPOSITION_TAXONOMY,
} from "@/lib/fund-composition/assignments";
import {
  CompositionParseError,
  parseCompositionFile,
  parseCompositionText,
  type CompositionBreakdown,
  type CompositionDimension,
  type CompositionWeight,
  type CompositionParseResult,
} from "@/lib/fund-composition/parse";
import { getCategoryLabel } from "@/lib/taxonomy-labels";
import type { AssetExposure } from "@/lib/types";
import { cn } from "@/lib/utils";
import {
  Button,
  Checkbox,
  DatePickerInput,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Icons,
  Textarea,
  useNumberFormatting,
} from "@wealthfolio/ui";
import { AnimatedToggleGroup } from "@wealthfolio/ui/components/ui/animated-toggle-group";
import { format } from "date-fns";
import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";

type Mode = "file" | "paste";

const PREVIEW_ROWS = 6;
const FILE_TYPES =
  ".csv,.xlsx,.txt,.tsv,text/csv,application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

interface ImportCompositionDialogProps {
  asset: AssetExposure | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

function today(): string {
  return format(new Date(), "yyyy-MM-dd");
}

/** Reads an issuer's composition file or a pasted breakdown, shows what was understood, saves it. */
export function ImportCompositionDialog({
  asset,
  open,
  onOpenChange,
}: ImportCompositionDialogProps) {
  const { t } = useTranslation();
  const [mode, setMode] = useState<Mode>("file");
  const [fileName, setFileName] = useState<string | null>(null);
  const [fileResult, setFileResult] = useState<CompositionParseResult | null>(null);
  const [fileError, setFileError] = useState<string | null>(null);
  const [isReading, setIsReading] = useState(false);
  const [text, setText] = useState("");
  const [asOf, setAsOf] = useState<string | null>(null);
  const [skipped, setSkipped] = useState<Set<CompositionDimension>>(new Set());
  const [isDragging, setIsDragging] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);
  const replace = useReplaceAssetTaxonomyAssignments();
  const { data: regions } = useTaxonomy(open ? "regions" : null);

  const knownCountries = useMemo(
    () =>
      regions?.categories ? new Set(regions.categories.map((category) => category.id)) : undefined,
    [regions?.categories],
  );

  const errorMessage = (error: unknown) => {
    const code = error instanceof CompositionParseError ? error.code : "unreadable";
    return t(`settings:fund_exposure.import.error_${code.replace("-", "_")}`);
  };

  const pasted = useMemo((): { result: CompositionParseResult | null; error: string | null } => {
    if (mode !== "paste" || !text.trim()) return { result: null, error: null };
    try {
      return { result: parseCompositionText(text), error: null };
    } catch (error) {
      return { result: null, error: errorMessage(error) };
    }
    // errorMessage only depends on t
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mode, text, t]);

  const result = mode === "file" ? fileResult : pasted.result;
  const error = mode === "file" ? fileError : pasted.error;
  const effectiveAsOf = asOf ?? result?.asOf ?? today();

  const plans = useMemo(() => {
    if (!asset || !result) return null;
    return {
      countries: compositionAssignments(
        asset.assetId,
        "countries",
        result.countries,
        effectiveAsOf,
        knownCountries,
      ),
      sectors: compositionAssignments(asset.assetId, "sectors", result.sectors, effectiveAsOf),
    };
  }, [asset, result, effectiveAsOf, knownCountries]);

  const dimensions = (["countries", "sectors"] as const).filter(
    (dimension) => (plans?.[dimension].assignments.length ?? 0) > 0,
  );
  const selected = dimensions.filter((dimension) => !skipped.has(dimension));

  const reset = () => {
    setMode("file");
    setFileName(null);
    setFileResult(null);
    setFileError(null);
    setText("");
    setAsOf(null);
    setSkipped(new Set());
  };

  // Starts afresh on each opening (resetting on close would flash the empty form while the
  // dialog fades out).
  const assetId = asset?.assetId;
  useEffect(() => {
    if (open) reset();
    // reset only sets state
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, assetId]);

  const close = (next: boolean) => onOpenChange(next);

  const readFile = async (file: File) => {
    setFileName(file.name);
    setFileResult(null);
    setFileError(null);
    setAsOf(null);
    setIsReading(true);
    try {
      setFileResult(await parseCompositionFile(new Uint8Array(await file.arrayBuffer())));
    } catch (readError) {
      setFileError(errorMessage(readError));
    } finally {
      setIsReading(false);
    }
  };

  const save = async () => {
    if (!asset || !plans || selected.length === 0) return;
    // Countries and sectors are two classifications, saved one after the other: when the second
    // fails, the first is saved all the same. Say so, and leave only the failed one ticked.
    const saved: CompositionDimension[] = [];
    try {
      for (const dimension of selected) {
        const plan = plans[dimension];
        await replace.mutateAsync({
          assetId: asset.assetId,
          taxonomyId: plan.taxonomyId,
          assignments: plan.assignments,
        });
        saved.push(dimension);
      }
      toast.success(t("settings:fund_exposure.import.saved", { name: asset.name || asset.symbol }));
      close(false);
    } catch (saveError) {
      const description = saveError instanceof Error ? saveError.message : String(saveError);
      if (saved.length > 0) {
        setSkipped((previous) => new Set([...previous, ...saved]));
        toast.error(
          t("settings:fund_exposure.import.save_partial", {
            saved: saved.map((dimension) => t(`settings:fund_exposure.${dimension}`)).join(", "),
          }),
          { description },
        );
      } else {
        toast.error(t("settings:fund_exposure.import.save_failed"), { description });
      }
    }
  };

  return (
    <Dialog open={open} onOpenChange={close}>
      <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>{t("settings:fund_exposure.import.title")}</DialogTitle>
          <DialogDescription>
            {asset ? (
              <span className="text-foreground font-medium">
                {asset.name || asset.symbol}
                {asset.name && asset.symbol ? ` · ${asset.symbol}` : ""}
              </span>
            ) : null}{" "}
            {t("settings:fund_exposure.import.description")}
          </DialogDescription>
        </DialogHeader>

        <div className="space-y-4">
          <AnimatedToggleGroup
            value={mode}
            onValueChange={(value: Mode) => setMode(value)}
            items={[
              { value: "file", label: t("settings:fund_exposure.import.mode_file") },
              { value: "paste", label: t("settings:fund_exposure.import.mode_paste") },
            ]}
            size="sm"
            aria-label={t("settings:fund_exposure.import.title")}
          />

          {mode === "file" ? (
            <div
              role="button"
              tabIndex={0}
              onClick={() => inputRef.current?.click()}
              onKeyDown={(event) => {
                if (event.key === "Enter" || event.key === " ") {
                  event.preventDefault();
                  inputRef.current?.click();
                }
              }}
              onDragOver={(event) => {
                event.preventDefault();
                setIsDragging(true);
              }}
              onDragLeave={() => setIsDragging(false)}
              onDrop={(event) => {
                event.preventDefault();
                setIsDragging(false);
                const file = event.dataTransfer.files?.[0];
                if (file) void readFile(file);
              }}
              className={cn(
                "hover:border-primary/50 hover:bg-muted/40 flex cursor-pointer flex-col items-center gap-1.5 rounded-lg border border-dashed px-4 py-6 text-center transition-colors",
                isDragging && "border-primary bg-primary/5",
              )}
            >
              <Icons.FileSpreadsheet className="text-muted-foreground size-6" aria-hidden="true" />
              <span className="text-sm font-medium">
                {fileName ?? t("settings:fund_exposure.import.drop")}
              </span>
              <span className="text-muted-foreground text-xs">
                {isReading
                  ? t("settings:fund_exposure.import.reading")
                  : t("settings:fund_exposure.import.formats")}
              </span>
              <input
                ref={inputRef}
                type="file"
                accept={FILE_TYPES}
                className="hidden"
                onChange={(event) => {
                  const file = event.target.files?.[0];
                  if (file) void readFile(file);
                  event.target.value = "";
                }}
              />
            </div>
          ) : (
            <Textarea
              value={text}
              onChange={(event) => setText(event.target.value)}
              rows={7}
              placeholder={t("settings:fund_exposure.import.paste_placeholder")}
              className="font-mono text-xs"
            />
          )}

          <p className="text-muted-foreground flex gap-2 text-xs">
            <Icons.Info className="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
            <span>{t("settings:fund_exposure.import.synthetic_note")}</span>
          </p>

          {error && (
            <p className="text-destructive flex items-start gap-2 text-sm" role="alert">
              <Icons.AlertCircle className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
              {error}
            </p>
          )}

          {result && plans && (
            <div className="space-y-3 rounded-lg border p-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="text-muted-foreground text-xs">
                  {t(`settings:fund_exposure.import.read_${result.shape}`, {
                    count: result.lines,
                  })}
                </span>
                <label className="flex items-center gap-2 text-xs">
                  <span className="text-muted-foreground">
                    {t("settings:fund_exposure.import.as_of")}
                  </span>
                  <DatePickerInput
                    value={effectiveAsOf}
                    onChange={(date) => setAsOf(date ? format(date, "yyyy-MM-dd") : null)}
                    className="w-40"
                  />
                </label>
              </div>
              <div className="grid gap-3 sm:grid-cols-2">
                {(["countries", "sectors"] as const).map((dimension) => (
                  <BreakdownPreview
                    key={dimension}
                    dimension={dimension}
                    breakdown={result[dimension]}
                    missing={plans[dimension].missing}
                    checked={!skipped.has(dimension) && dimensions.includes(dimension)}
                    disabled={!dimensions.includes(dimension)}
                    onCheckedChange={(checked) =>
                      setSkipped((previous) => {
                        const next = new Set(previous);
                        if (checked) next.delete(dimension);
                        else next.add(dimension);
                        return next;
                      })
                    }
                  />
                ))}
              </div>
              <p className="text-muted-foreground text-xs">
                {t("settings:fund_exposure.import.replace_note")}
              </p>
            </div>
          )}
        </div>

        <DialogFooter>
          <Button variant="outline" onClick={() => close(false)}>
            {t("common:cancel")}
          </Button>
          <Button onClick={save} disabled={selected.length === 0 || replace.isPending}>
            {replace.isPending && <Icons.Spinner className="me-2 size-4 animate-spin" />}
            {t("settings:fund_exposure.import.save")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function BreakdownPreview({
  dimension,
  breakdown,
  missing,
  checked,
  disabled,
  onCheckedChange,
}: {
  dimension: CompositionDimension;
  breakdown: CompositionBreakdown;
  missing: CompositionWeight[];
  checked: boolean;
  disabled: boolean;
  onCheckedChange: (checked: boolean) => void;
}) {
  const { t } = useTranslation();
  const numbers = useNumberFormatting();
  const taxonomyId = COMPOSITION_TAXONOMY[dimension];
  const missingShare = missing.reduce((sum, weight) => sum + weight.percent, 0);
  const recognised =
    breakdown.weights.reduce((sum, weight) => sum + weight.percent, 0) - missingShare;
  const unmatched = breakdown.unmatched.reduce((sum, line) => sum + line.percent, 0) + missingShare;
  const unmatchedNames = [
    ...breakdown.unmatched.map((line) => line.label),
    ...missing.map((weight) => weight.label),
  ];
  const missingKeys = new Set(missing.map((weight) => weight.key));
  const kept = breakdown.weights.filter((weight) => !missingKeys.has(weight.key));
  const shown = kept.slice(0, PREVIEW_ROWS);
  const percent = (value: number) => numbers.formatPercent(value / 100, { digits: 1 });
  const id = `composition-${dimension}`;

  return (
    <div className={cn("rounded-md border p-2.5", disabled && "opacity-60")}>
      <label htmlFor={id} className="flex items-center gap-2 text-sm font-medium">
        <Checkbox
          id={id}
          checked={checked}
          disabled={disabled}
          onCheckedChange={(value) => onCheckedChange(value === true)}
        />
        {t(`settings:fund_exposure.import.dimension_${dimension}`)}
        <span className="text-muted-foreground ms-auto text-xs font-normal tabular-nums">
          {disabled
            ? t("settings:fund_exposure.import.nothing_found")
            : t("settings:fund_exposure.import.recognised", { share: percent(recognised) })}
        </span>
      </label>
      {shown.length > 0 && (
        <ul className="mt-2 space-y-1 text-xs">
          {shown.map((weight) => (
            <li key={weight.key} className="flex items-baseline justify-between gap-3">
              <span className="truncate">
                {getCategoryLabel(
                  t,
                  taxonomyId,
                  compositionCategoryId(dimension, weight.key),
                  weight.label,
                )}
              </span>
              <span className="text-muted-foreground tabular-nums">{percent(weight.percent)}</span>
            </li>
          ))}
          {kept.length > shown.length && (
            <li className="text-muted-foreground">
              {t("settings:fund_exposure.import.more", {
                count: kept.length - shown.length,
              })}
            </li>
          )}
        </ul>
      )}
      {(unmatched > 0.05 || breakdown.excludedPercent > 0.05) && (
        <div className="text-muted-foreground mt-2 space-y-0.5 border-t pt-2 text-xs">
          {unmatched > 0.05 && (
            <div>
              {t("settings:fund_exposure.import.unmatched", {
                share: percent(unmatched),
                names: unmatchedNames.slice(0, 3).join(", "),
              })}
            </div>
          )}
          {breakdown.excludedPercent > 0.05 && (
            <div>
              {t("settings:fund_exposure.import.excluded", {
                share: percent(breakdown.excludedPercent),
              })}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
