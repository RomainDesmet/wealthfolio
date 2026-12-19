import { HoldingPerformancePercent } from "@/components/holding-performance-percent";
import { TickerAvatar } from "@/components/ticker-avatar";
import { useBalancePrivacy } from "@/hooks/use-balance-privacy";
import {
  exposureConcentration,
  lineConcentration,
  type ExposureConcentration,
} from "@/lib/exposure";
import { getCategoryLabel } from "@/lib/taxonomy-labels";
import type { Holding, LookThroughExposure } from "@/lib/types";
import { cn } from "@/lib/utils";
import {
  AmountDisplay,
  Button,
  Icons,
  Card,
  CardContent,
  CardHeader,
  CardTitle,
  Skeleton,
  Tooltip,
  TooltipContent,
  TooltipTrigger,
  useNumberFormatting,
} from "@wealthfolio/ui";
import { Popover, PopoverContent, PopoverTrigger } from "@wealthfolio/ui/components/ui/popover";
import { useMemo, useState, type ReactNode } from "react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { Link } from "react-router-dom";
import { getConcentration, getTopMovers } from "./holdings-highlights";

interface HighlightProps {
  holdings: Holding[];
  currency: string;
  isLoading: boolean;
}

function HoldingRow({ holding, children }: { holding: Holding; children: ReactNode }) {
  const instrument = holding.instrument;
  const className =
    "border-border flex items-center justify-between gap-3 border-b py-3 transition-colors last:border-0";
  const content = (
    <>
      <div className="flex min-w-0 flex-1 items-center gap-3">
        <TickerAvatar
          symbol={instrument?.symbol ?? holding.id}
          exchangeMic={instrument?.exchangeMic}
          instrumentType={instrument?.instrumentType}
          assetId={instrument?.id}
          className="size-9 shrink-0"
        />
        <div className="flex min-w-0 flex-col">
          <span className="truncate text-sm font-semibold">{instrument?.symbol ?? holding.id}</span>
          <span className="text-muted-foreground truncate text-xs">{instrument?.name}</span>
        </div>
      </div>
      <div className="flex shrink-0 flex-col items-end gap-1">{children}</div>
    </>
  );
  return instrument?.id ? (
    <Link
      to={`/holdings/${encodeURIComponent(instrument.id)}`}
      className={cn(className, "hover:bg-muted/30")}
    >
      {content}
    </Link>
  ) : (
    <div className={className}>{content}</div>
  );
}

export function HighlightTitle({ title, description }: { title: string; description: string }) {
  const { t } = useTranslation();
  return (
    <div className="flex items-center gap-1.5">
      <CardTitle className="text-muted-foreground text-sm font-medium tracking-wider uppercase">
        {title}
      </CardTitle>
      <Popover>
        <PopoverTrigger
          render={
            <Button
              variant="ghost"
              size="icon"
              className="text-muted-foreground/60 hover:text-foreground h-6 w-6 shrink-0 rounded-full p-0"
              aria-label={t("common:component.more_info_about", { label: title })}
            />
          }
        >
          <Icons.Info className="h-3.5 w-3.5" aria-hidden="true" />
        </PopoverTrigger>
        <PopoverContent className="w-64 text-xs" side="top" align="start">
          {description}
        </PopoverContent>
      </Popover>
    </div>
  );
}

function LoadingRows() {
  return (
    <div className="space-y-4 py-3">
      {[0, 1, 2].map((i) => (
        <Skeleton key={i} className="h-10 w-full" />
      ))}
    </div>
  );
}

export function TopMoversCard({ holdings, currency, isLoading }: HighlightProps) {
  const { t } = useTranslation();
  const { isBalanceHidden } = useBalancePrivacy();
  const [mode, setMode] = useState<"amount" | "percent">("amount");
  const movers = useMemo(() => getTopMovers(holdings, mode), [holdings, mode]);
  return (
    <Card>
      <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-2 space-y-0 pb-3">
        <HighlightTitle
          title={t("insights:highlights.movers")}
          description={t("insights:highlights.daily")}
        />
        <div
          className="bg-muted/50 flex rounded-full p-1"
          role="group"
          aria-label={t("insights:highlights.rank_by")}
        >
          {(["amount", "percent"] as const).map((value) => (
            <button
              key={value}
              type="button"
              aria-pressed={mode === value}
              onClick={() => setMode(value)}
              className={cn(
                "rounded-full px-3 py-1 text-xs transition-colors",
                mode === value
                  ? "bg-background text-foreground shadow-sm"
                  : "text-muted-foreground hover:text-foreground",
              )}
            >
              {value === "amount" ? currency : "%"}
            </button>
          ))}
        </div>
      </CardHeader>
      <CardContent>
        {isLoading ? (
          <LoadingRows />
        ) : (
          (["gainers", "losers"] as const).map((group) => (
            <div key={group} className="mt-3 first:mt-0">
              <h3 className="text-muted-foreground text-2xs font-medium tracking-wider uppercase">
                {t(`insights:highlights.${group}`)}
              </h3>
              {movers[group].length === 0 ? (
                <p className="text-muted-foreground py-4 text-xs">
                  {t("insights:highlights.no_moves")}
                </p>
              ) : (
                movers[group].map((holding) => (
                  <HoldingRow key={holding.id} holding={holding}>
                    {holding.dayChange?.base != null && Number.isFinite(holding.dayChange.base) ? (
                      <AmountDisplay
                        value={holding.dayChange.base}
                        currency={currency}
                        isHidden={isBalanceHidden}
                        colorFormat={!isBalanceHidden}
                        className="text-sm font-semibold"
                      />
                    ) : (
                      <span className="text-muted-foreground text-sm">—</span>
                    )}
                    {isBalanceHidden ? (
                      <span className="text-muted-foreground text-xs">••••</span>
                    ) : (
                      <HoldingPerformancePercent
                        value={
                          holding.dayChangePct != null && Number.isFinite(holding.dayChangePct)
                            ? holding.dayChangePct
                            : null
                        }
                        variant="badge"
                        className="min-w-15 justify-center text-xs"
                      />
                    )}
                  </HoldingRow>
                ))
              )}
            </div>
          ))
        )}
      </CardContent>
    </Card>
  );
}

interface ConcentrationProps extends HighlightProps {
  /** Look-through exposure, for the equivalent numbers of countries and sectors. */
  exposure?: LookThroughExposure;
}

/** Equivalent count, rounded the way it is read: "4.2" under ten, whole numbers above. */
function formatEquivalent(
  value: number,
  formatDecimal: ReturnType<typeof useNumberFormatting>["formatDecimal"],
) {
  const digits = value < 10 ? 1 : 0;
  return formatDecimal(value, { minimumFractionDigits: digits, maximumFractionDigits: digits });
}

function ExposureTile({
  label,
  concentration,
  totalKey,
  hint,
}: {
  label: string;
  concentration: ExposureConcentration | null;
  /** Translation key of "N countries in all" (or sectors), with a count. */
  totalKey: string;
  hint: string;
}) {
  const { t } = useTranslation();
  const formatting = useNumberFormatting();
  const { isBalanceHidden } = useBalancePrivacy();
  const tile = (
    <div className="hover:bg-muted/60 flex items-baseline justify-between gap-3 rounded-md px-3 py-1.5 transition-colors sm:block sm:py-2">
      <div className="text-muted-foreground text-xs sm:truncate">{label}</div>
      <div className="text-lg font-semibold whitespace-nowrap tabular-nums sm:mt-0.5">
        {concentration
          ? `≈ ${formatEquivalent(concentration.effective, formatting.formatDecimal)}`
          : "—"}
      </div>
    </div>
  );
  if (!concentration) {
    return (
      <Tooltip>
        <TooltipTrigger delay={250} render={<div className="cursor-default" />}>
          {tile}
        </TooltipTrigger>
        <TooltipContent className="max-w-64">{hint}</TooltipContent>
      </Tooltip>
    );
  }
  const percent = (value: number) =>
    isBalanceHidden ? "••••" : formatting.formatPercent(value, { digits: 0 });
  return (
    <Tooltip>
      <TooltipTrigger delay={250} render={<div className="cursor-default" />}>
        {tile}
      </TooltipTrigger>
      <TooltipContent className="max-w-64 space-y-0.5">
        <div>{t(totalKey, { count: concentration.count })}</div>
        {concentration.largest && (
          <div>
            {t("insights:highlights.score.largest_of", {
              name: concentration.largest.name,
              share: percent(concentration.largest.share),
            })}
          </div>
        )}
        <div className="opacity-75">
          {t("insights:highlights.score.covered_part", {
            share: percent(Math.min(concentration.coveredShare, 1)),
          })}
        </div>
      </TooltipContent>
    </Tooltip>
  );
}

function localizeLargest(
  concentration: ExposureConcentration | null,
  taxonomyId: string,
  t: TFunction,
): ExposureConcentration | null {
  if (!concentration?.largest) return concentration;
  const { id, name } = concentration.largest;
  return {
    ...concentration,
    largest: { ...concentration.largest, name: getCategoryLabel(t, taxonomyId, id, name) },
  };
}

export function ConcentrationCard({ holdings, exposure, currency, isLoading }: ConcentrationProps) {
  const { t } = useTranslation();
  const formatting = useNumberFormatting();
  const { isBalanceHidden } = useBalancePrivacy();
  const concentration = useMemo(() => getConcentration(holdings), [holdings]);
  const lines = useMemo(() => lineConcentration(holdings), [holdings]);
  const countries = useMemo(
    () =>
      localizeLargest(
        exposureConcentration(exposure?.countries, exposure?.totalValue ?? 0),
        "regions",
        t,
      ),
    [exposure, t],
  );
  const sectors = useMemo(
    () =>
      localizeLargest(
        exposureConcentration(exposure?.sectors, exposure?.totalValue ?? 0),
        "industries_gics",
        t,
      ),
    [exposure, t],
  );
  const percent = (value: number) => (isBalanceHidden ? "••••" : formatting.formatPercent(value));
  const equivalentLines = lines
    ? formatEquivalent(lines.effectiveLines, formatting.formatDecimal)
    : null;
  return (
    <Card>
      <CardHeader className="pb-3">
        <HighlightTitle
          title={t("insights:highlights.concentration")}
          description={t("insights:highlights.score.description")}
        />
      </CardHeader>
      <CardContent>
        {isLoading ? (
          <LoadingRows />
        ) : concentration && concentration.holdings.length > 0 ? (
          <>
            {/* No score for a portfolio with a short line; the positions below still show. */}
            {lines && (
              <div
                className="bg-muted/30 mb-2 rounded-lg border px-1 pt-3 pb-1"
                data-testid="concentration-score"
              >
                <div className="flex flex-wrap items-baseline gap-x-2 px-3">
                  <span className="text-2xl font-semibold tabular-nums">≈ {equivalentLines}</span>
                  <span className="text-muted-foreground text-sm">
                    {t("insights:highlights.score.equal_lines", {
                      count: Math.max(1, Math.round(lines.effectiveLines)),
                    })}
                  </span>
                </div>
                <p className="text-muted-foreground mt-0.5 px-3 text-xs">
                  {t("insights:highlights.score.sentence", { count: lines.lines })}
                </p>
                <div className="mt-2 grid grid-cols-1 sm:grid-cols-3">
                  <Tooltip>
                    <TooltipTrigger delay={250} render={<div className="cursor-default" />}>
                      <div className="hover:bg-muted/60 flex items-baseline justify-between gap-3 rounded-md px-3 py-1.5 transition-colors sm:block sm:py-2">
                        <div className="text-muted-foreground text-xs sm:truncate">
                          {t("insights:highlights.score.top_ten")}
                        </div>
                        <div className="text-lg font-semibold whitespace-nowrap tabular-nums sm:mt-0.5">
                          {percent(lines.topTenShare)}
                        </div>
                      </div>
                    </TooltipTrigger>
                    <TooltipContent className="max-w-64">
                      {t("insights:highlights.score.top_ten_hint", {
                        count: Math.min(10, lines.lines),
                      })}
                    </TooltipContent>
                  </Tooltip>
                  <ExposureTile
                    label={t("insights:highlights.score.countries")}
                    concentration={countries}
                    totalKey="insights:highlights.score.countries_total"
                    hint={t("insights:highlights.score.no_composition")}
                  />
                  <ExposureTile
                    label={t("insights:highlights.score.sectors")}
                    concentration={sectors}
                    totalKey="insights:highlights.score.sectors_total"
                    hint={t("insights:highlights.score.no_composition")}
                  />
                </div>
              </div>
            )}
            <div className="bg-muted/30 mb-2 grid grid-cols-2 divide-x rounded-lg border py-3">
              <div className="px-4">
                <div className="text-muted-foreground text-xs">
                  {t("insights:highlights.largest")}
                </div>
                <div className="mt-1 text-xl font-semibold tabular-nums">
                  {percent(concentration.largestWeight)}
                </div>
              </div>
              <div className="px-4">
                <div className="text-muted-foreground text-xs">
                  {t("insights:highlights.top_five")}
                </div>
                <div className="mt-1 text-xl font-semibold tabular-nums">
                  {percent(concentration.topFiveWeight)}
                </div>
              </div>
            </div>
            {concentration.holdings.map((holding) => (
              <HoldingRow key={holding.id} holding={holding}>
                <span className="text-sm font-semibold tabular-nums">
                  {percent(holding.marketValue.base / concentration.total)}
                </span>
                <AmountDisplay
                  value={holding.marketValue.base}
                  currency={currency}
                  isHidden={isBalanceHidden}
                  className="text-muted-foreground text-xs"
                />
              </HoldingRow>
            ))}
          </>
        ) : (
          <p className="text-muted-foreground py-6 text-sm">
            {t("insights:highlights.concentration_unavailable")}
          </p>
        )}
      </CardContent>
    </Card>
  );
}
