import { ClassificationSheet } from "@/components/classification/classification-sheet";
import { TickerAvatar } from "@/components/ticker-avatar";
import { useBalancePrivacy } from "@/hooks/use-balance-privacy";
import { useLookThroughExposure } from "@/hooks/use-look-through-exposure";
import { compositionAgeDays, isStaleComposition } from "@/lib/exposure";
import type { AccountScope, AssetExposure, ExposureAssetKind, ExposureCoverage } from "@/lib/types";
import { cn } from "@/lib/utils";
import {
  Button,
  Card,
  Icons,
  Skeleton,
  Tooltip,
  TooltipContent,
  TooltipTrigger,
  useDateFormatting,
  useNumberFormatting,
} from "@wealthfolio/ui";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { SettingsHeader } from "../../settings-header";
import { ImportCompositionDialog } from "./import-composition-dialog";

const ALL_ACCOUNTS: AccountScope = { type: "all" };
const KIND_ORDER: ExposureAssetKind[] = ["fund", "stock", "other", "crypto"];
/** A classification describing at least this share of an asset counts as complete. */
const COMPLETE = 0.995;

/**
 * Settings › Classifications › Fund exposure: what is known of the countries and sectors inside
 * each holding, where it comes from and how old it is, with the import of an issuer's file.
 */
export default function FundExposurePage() {
  const { t } = useTranslation();
  const { exposure, isLoading } = useLookThroughExposure(ALL_ACCOUNTS);
  // The asset stays set while the dialogs fade out, so their content does not vanish first.
  const [importing, setImporting] = useState<AssetExposure | null>(null);
  const [importOpen, setImportOpen] = useState(false);
  const [editing, setEditing] = useState<AssetExposure | null>(null);

  const groups = useMemo(() => {
    const assets = [...(exposure?.assets ?? [])].sort((a, b) => b.value - a.value);
    return KIND_ORDER.map((kind) => ({
      kind,
      assets: assets.filter((asset) => asset.kind === kind),
    })).filter((group) => group.assets.length > 0);
  }, [exposure?.assets]);

  return (
    <div className="space-y-6">
      <SettingsHeader
        heading={t("settings:fund_exposure.title")}
        text={t("settings:fund_exposure.description")}
        backTo="/settings/taxonomies"
      />

      <Card className="grid gap-3 p-4 text-sm sm:grid-cols-3">
        <HowTo
          icon={<Icons.FileSpreadsheet className="size-4" />}
          title={t("settings:fund_exposure.howto.funds_title")}
        >
          {t("settings:fund_exposure.howto.funds")}
        </HowTo>
        <HowTo
          icon={<Icons.Pencil className="size-4" />}
          title={t("settings:fund_exposure.howto.stocks_title")}
        >
          {t("settings:fund_exposure.howto.stocks")}
        </HowTo>
        <HowTo
          icon={<Icons.Bitcoin className="size-4" />}
          title={t("settings:fund_exposure.howto.crypto_title")}
        >
          {t("settings:fund_exposure.howto.crypto")}
        </HowTo>
      </Card>

      {isLoading && !exposure ? (
        <div className="space-y-2">
          {[0, 1, 2, 3].map((row) => (
            <Skeleton key={row} className="h-14 w-full" />
          ))}
        </div>
      ) : groups.length === 0 ? (
        <p className="text-muted-foreground py-8 text-center text-sm">
          {t("settings:fund_exposure.empty")}
        </p>
      ) : (
        groups.map((group) => (
          <section key={group.kind} className="space-y-2">
            <h2 className="text-muted-foreground text-xs font-medium tracking-wider uppercase">
              {t(`settings:fund_exposure.kind_${group.kind}`)}
            </h2>
            <Card className="divide-y">
              {group.assets.map((asset) => (
                <AssetRow
                  key={asset.assetId}
                  asset={asset}
                  totalValue={exposure?.totalValue ?? 0}
                  onImport={() => {
                    setImporting(asset);
                    setImportOpen(true);
                  }}
                  onEdit={() => setEditing(asset)}
                />
              ))}
            </Card>
          </section>
        ))
      )}

      <ImportCompositionDialog asset={importing} open={importOpen} onOpenChange={setImportOpen} />
      <ClassificationSheet
        open={!!editing}
        onOpenChange={(open) => !open && setEditing(null)}
        assetId={editing?.assetId ?? ""}
        assetSymbol={editing?.symbol}
        assetName={editing?.name}
        assetExchangeMic={editing?.exchangeMic}
      />
    </div>
  );
}

function HowTo({
  icon,
  title,
  children,
}: {
  icon: React.ReactNode;
  title: string;
  children: React.ReactNode;
}) {
  return (
    <div className="flex gap-2.5">
      <span className="bg-muted text-muted-foreground mt-0.5 flex size-7 shrink-0 items-center justify-center rounded-md">
        {icon}
      </span>
      <div className="min-w-0">
        <div className="font-medium">{title}</div>
        <p className="text-muted-foreground text-xs leading-relaxed">{children}</p>
      </div>
    </div>
  );
}

function AssetRow({
  asset,
  totalValue,
  onImport,
  onEdit,
}: {
  asset: AssetExposure;
  totalValue: number;
  onImport: () => void;
  onEdit: () => void;
}) {
  const { t } = useTranslation();
  const numbers = useNumberFormatting();
  const { isBalanceHidden } = useBalancePrivacy();
  const isCrypto = asset.kind === "crypto";
  const share = totalValue > 0 ? asset.value / totalValue : 0;

  return (
    <div className="flex flex-wrap items-center gap-x-4 gap-y-2 px-4 py-3">
      <div className="flex min-w-0 flex-1 basis-64 items-center gap-3">
        <TickerAvatar
          symbol={asset.symbol}
          exchangeMic={asset.exchangeMic}
          assetId={asset.assetId}
          className="size-8 shrink-0"
        />
        <div className="min-w-0">
          <div className="truncate text-sm font-semibold">{asset.name || asset.symbol}</div>
          <div className="text-muted-foreground truncate text-xs">
            {asset.symbol}
            {" · "}
            {isBalanceHidden
              ? "••••"
              : t("settings:fund_exposure.share_of_investments", {
                  share: numbers.formatPercent(share, { digits: 1 }),
                })}
          </div>
        </div>
      </div>
      {isCrypto ? (
        <span className="text-muted-foreground text-xs">
          {t("settings:fund_exposure.crypto_apart")}
        </span>
      ) : (
        <div className="ms-auto flex flex-wrap items-center justify-end gap-x-3 gap-y-2">
          <div className="flex items-center gap-1.5">
            <CoverageChip
              label={t("settings:fund_exposure.countries")}
              coverage={asset.countries}
            />
            <CoverageChip label={t("settings:fund_exposure.sectors")} coverage={asset.sectors} />
          </div>
          <div className="flex items-center gap-1">
            {/* Funds first of all, but a fund filed as a stock must be importable too. */}
            <Button
              variant={asset.kind === "fund" ? "outline" : "ghost"}
              size="sm"
              onClick={onImport}
            >
              <Icons.Import className="me-1.5 size-3.5" aria-hidden="true" />
              {t("settings:fund_exposure.import_action")}
            </Button>
            <Button
              variant="ghost"
              size="sm"
              onClick={onEdit}
              aria-label={t("settings:fund_exposure.edit_label", {
                name: asset.name || asset.symbol,
              })}
            >
              <Icons.Pencil className="size-3.5 sm:me-1.5" aria-hidden="true" />
              <span className="hidden sm:inline">{t("settings:fund_exposure.edit_action")}</span>
            </Button>
          </div>
        </div>
      )}
    </div>
  );
}

function sourceLabel(t: ReturnType<typeof useTranslation>["t"], source: string): string {
  switch (source) {
    case "import":
      return t("settings:fund_exposure.source_import");
    case "manual":
      return t("settings:fund_exposure.source_manual");
    case "AUTO":
      return t("settings:fund_exposure.source_auto");
    case "ai":
      return t("settings:fund_exposure.source_ai");
    default:
      return t("settings:fund_exposure.source_other");
  }
}

/** Country or sector coverage of one holding: complete, partial or missing, with its origin. */
function CoverageChip({ label, coverage }: { label: string; coverage: ExposureCoverage }) {
  const { t } = useTranslation();
  const numbers = useNumberFormatting();
  const dates = useDateFormatting();
  const stale = isStaleComposition(coverage.asOf);
  const state =
    coverage.covered >= COMPLETE ? "complete" : coverage.covered > 0 ? "partial" : "missing";
  // A fund only filed under its domicile by the data provider: its composition is to import.
  const toImport = state === "missing" && !!coverage.autoIgnored;
  const age = compositionAgeDays(coverage.asOf);

  return (
    <Tooltip>
      <TooltipTrigger
        delay={200}
        render={
          <span
            className={cn(
              "inline-flex cursor-default items-center gap-1 rounded-full border px-2 py-0.5 text-xs tabular-nums",
              state === "complete" && !stale && "border-success/30 bg-success/10 text-success",
              state === "complete" && stale && "border-warning/40 bg-warning/10 text-warning",
              state === "partial" && "border-warning/40 bg-warning/10 text-warning",
              state === "missing" &&
                !toImport &&
                "text-muted-foreground border-muted-foreground/40 border-dashed",
              toImport && "border-warning/40 text-warning border-dashed",
            )}
          />
        }
      >
        {state === "complete" ? (
          stale ? (
            <Icons.Clock className="size-3" aria-hidden="true" />
          ) : (
            <Icons.CheckCircle className="size-3" aria-hidden="true" />
          )
        ) : null}
        {label}
        {state === "partial" && ` ${numbers.formatPercent(coverage.covered, { digits: 0 })}`}
        {toImport && ` · ${t("settings:fund_exposure.to_import")}`}
      </TooltipTrigger>
      <TooltipContent className="max-w-64 space-y-0.5">
        <div className="font-semibold">
          {state === "missing"
            ? t("settings:fund_exposure.coverage_missing")
            : t("settings:fund_exposure.coverage_share", {
                share: numbers.formatPercent(coverage.covered, { digits: 0 }),
                count: coverage.categories,
              })}
        </div>
        {toImport && <div>{t("settings:fund_exposure.auto_country_ignored")}</div>}
        {coverage.sources.length > 0 && (
          <div>{coverage.sources.map((source) => sourceLabel(t, source)).join(", ")}</div>
        )}
        {coverage.asOf && (
          <div>
            {t("settings:fund_exposure.as_of", {
              date: dates.formatDate(`${coverage.asOf}T12:00:00`, { dateStyle: "medium" }),
            })}
          </div>
        )}
        {stale && age !== null && (
          <div className="opacity-80">
            {t("settings:fund_exposure.stale", { count: Math.floor(age / 30.4) })}
          </div>
        )}
      </TooltipContent>
    </Tooltip>
  );
}
