import { getCategoryLabel, localizeAllocation } from "@/lib/taxonomy-labels";
import { CRYPTO_COLOR, mergeContributors, UNCOVERED_COLOR } from "@/lib/exposure";
import type { TFunction } from "i18next";
import { useAccountsSimplePerformance } from "@/hooks/use-accounts-simple-performance";
import type {
  Account,
  AccountValueSource,
  ExposureBreakdown,
  ExposureContributor,
  Holding,
  LookThroughExposure,
  PortfolioAllocations,
  TaxonomyAllocation,
} from "@/lib/types";
import { cn } from "@/lib/utils";
import {
  Card,
  CardTitle,
  Icons,
  PrivacyAmount,
  Skeleton,
  Tooltip,
  TooltipContent,
  TooltipTrigger,
  useNumberFormatting,
} from "@wealthfolio/ui";
import { useMemo, useState, useSyncExternalStore, type ReactElement } from "react";
import { Link } from "react-router-dom";
import { useTranslation } from "react-i18next";
import {
  fallbackPalette,
  getTreemapPaletteSnapshot,
  readableLabelColors,
  subscribeToTreemapTheme,
} from "@/pages/holdings/components/treemap-palette";
import {
  accountTreeWeights,
  buildBreakdownTree,
  currencyLensItems,
  OTHER_COLOR,
  paletteColor,
  toBreakdownNodes,
  withSyntheticRows,
  type BreakdownNode,
} from "./allocation-derivations";
import { LensSwitcher } from "./lens-switcher";

interface PortfolioExplorerProps {
  allocations?: PortfolioAllocations;
  holdings: Holding[];
  accounts: Account[];
  /** In-scope account ids — drives per-account valuations for the Accounts/Groups lenses. */
  accountIds?: string[];
  accountValuations?: AccountValueSource[];
  /** Country and sector exposure inside funds; drives the Countries lens and the coverage line. */
  exposure?: LookThroughExposure;
  currency: string;
  isLoading?: boolean;
  onOpenAllocation: (allocation: TaxonomyAllocation, categoryId?: string) => void;
}

/** Where fund compositions are imported and corrected. */
export const EXPOSURE_SETTINGS_PATH = "/settings/taxonomies/exposure";

interface Lens {
  key: string;
  label: string;
  unit: string;
  nodes: BreakdownNode[];
  /** Underlying item count when it differs from the top-level row count (grouped rows). */
  count?: number;
  /** Taxonomy backing the lens; when present, leaf rows open the detail sheet. */
  allocation?: TaxonomyAllocation;
  /** Look-through lens (sectors, countries, regions): its coverage of the invested value. */
  lookThrough?: { breakdown: ExposureBreakdown; totalValue: number };
  /** Assets behind each row, by row id (look-through lenses). */
  contributors?: Map<string, ExposureContributor[]>;
}

function sumOfCategories(allocation: TaxonomyAllocation | undefined): number {
  return (allocation?.categories ?? []).reduce((s, c) => s + (c.value > 0 ? c.value : 0), 0);
}

/** Rows kept before the rest collapse into one "Other" row; the labels count rows, not underlying items. */
const COLLAPSED_TOP_N = 5;

function sumValue(nodes: BreakdownNode[]): number {
  return nodes.reduce((s, n) => s + n.value, 0);
}

/** Collapse top-level nodes to top-N + an aggregated "Other" row (keeps children on the top-N). */
function collapseWeights(
  nodes: BreakdownNode[],
  topN: number,
  otherLabel: string,
): BreakdownNode[] {
  // "Not covered" and crypto rows stay visible and last: they are not small categories.
  const real = nodes.filter((node) => !node.synthetic);
  const synthetic = nodes.filter((node) => node.synthetic);
  if (real.length <= topN + 1) return nodes;
  const top = real.slice(0, topN);
  const rest = real.slice(topN);
  return [
    ...top,
    {
      id: "__other__",
      name: otherLabel,
      value: rest.reduce((s, n) => s + n.value, 0),
      percentage: rest.reduce((s, n) => s + n.percentage, 0),
      color: OTHER_COLOR,
      depth: 0,
    },
    ...synthetic,
  ];
}

function realCount(nodes: BreakdownNode[]): number {
  return nodes.filter((node) => !node.synthetic).length;
}

/** Lens rows from a look-through breakdown, flat (one row per country). */
function exposureNodes(
  breakdown: ExposureBreakdown,
  taxonomyId: string,
  t: TFunction,
): BreakdownNode[] {
  return withSyntheticRows(
    breakdown.categories
      .filter((category) => category.value > 0)
      .map((category, index) => ({
        id: category.categoryId,
        name: getCategoryLabel(t, taxonomyId, category.categoryId, category.categoryName),
        value: category.value,
        percentage: category.percentage,
        color: paletteColor(index),
        depth: 0,
      })),
  );
}

function contributorsById(breakdown: ExposureBreakdown): Map<string, ExposureContributor[]> {
  return new Map(
    breakdown.categories.map((category) => [category.categoryId, category.contributors]),
  );
}

/** Region rows gather their countries' contributors; country rows keep their own. */
function regionContributors(countries: ExposureBreakdown): Map<string, ExposureContributor[]> {
  const map = contributorsById(countries);
  const byGroup = new Map<string, typeof countries.categories>();
  for (const category of countries.categories) {
    const group = category.groupId ?? category.categoryId;
    byGroup.set(group, [...(byGroup.get(group) ?? []), category]);
  }
  for (const [group, categories] of byGroup) {
    if (!map.has(group) || categories.length > 1) map.set(group, mergeContributors(categories));
  }
  return map;
}

const TOOLTIP_CONTRIBUTORS = 5;

/** Which holdings make up a look-through row, as shares of the row (no amounts). */
function ContributorsTooltip({
  contributors,
  total,
  children,
}: {
  contributors: ExposureContributor[];
  total: number;
  children: ReactElement;
}) {
  const { t } = useTranslation();
  const numbers = useNumberFormatting();
  const shown = contributors.slice(0, TOOLTIP_CONTRIBUTORS);
  const hidden = contributors.length - shown.length;
  return (
    <Tooltip>
      <TooltipTrigger delay={250} render={children} />
      <TooltipContent side="top" align="start" className="max-w-72 px-3 py-2">
        <div className="mb-1 font-semibold">{t("insights:insights.explorer.contributors")}</div>
        <ul className="space-y-0.5">
          {shown.map((contributor) => (
            <li key={contributor.assetId} className="flex items-baseline justify-between gap-3">
              <span className="min-w-0 truncate">{contributor.name || contributor.symbol}</span>
              <span className="shrink-0 tabular-nums opacity-80">
                {numbers.formatPercent(total > 0 ? contributor.value / total : 0, { digits: 0 })}
              </span>
            </li>
          ))}
        </ul>
        {hidden > 0 && (
          <div className="mt-1 opacity-70">
            {t("insights:insights.explorer.contributors_more", { count: hidden })}
          </div>
        )}
      </TooltipContent>
    </Tooltip>
  );
}

/** How much of the invested value a look-through lens describes, with a way to complete it. */
function CoverageLine({
  breakdown,
  totalValue,
}: {
  breakdown: ExposureBreakdown;
  totalValue: number;
}) {
  const { t } = useTranslation();
  const numbers = useNumberFormatting();
  if (totalValue <= 0) return null;
  // Same precision as the rows below, so the line and the list agree.
  const share = (value: number) => numbers.formatPercent(value / totalValue, { digits: 1 });
  return (
    <div className="text-muted-foreground mt-2.5 flex flex-wrap items-center gap-x-2 gap-y-1 text-xs">
      <span className="inline-flex items-center gap-1">
        <Icons.Eye className="size-3.5" aria-hidden="true" />
        {t("insights:insights.explorer.look_through", { covered: share(breakdown.coveredValue) })}
      </span>
      {breakdown.uncoveredValue > 0 && (
        <span className="inline-flex items-center gap-1">
          <span
            className="inline-block size-2.5 rounded-sm"
            style={{ background: UNCOVERED_COLOR }}
            aria-hidden="true"
          />
          {t("insights:insights.explorer.not_covered_share", {
            share: share(breakdown.uncoveredValue),
          })}
        </span>
      )}
      {breakdown.cryptoValue > 0 && (
        <span className="inline-flex items-center gap-1">
          <span
            className="inline-block size-2.5 rounded-sm"
            style={{ background: CRYPTO_COLOR }}
            aria-hidden="true"
          />
          {t("insights:insights.explorer.crypto_share", { share: share(breakdown.cryptoValue) })}
        </span>
      )}
      <Link
        to={EXPOSURE_SETTINGS_PATH}
        className="text-foreground/80 hover:text-foreground ms-auto inline-flex items-center gap-0.5 font-medium underline-offset-2 hover:underline"
      >
        {breakdown.uncoveredValue > 0
          ? t("insights:insights.explorer.complete_compositions")
          : t("insights:insights.explorer.manage_compositions")}
        <Icons.ChevronRight className="size-3.5 rtl:rotate-180" aria-hidden="true" />
      </Link>
    </div>
  );
}

function SegmentedBar({ nodes }: { nodes: BreakdownNode[] }) {
  const numbers = useNumberFormatting();
  // Each label takes the theme's dark or light label colour, whichever reads better on
  // its segment, as the treemap's tiles do; both follow the theme and mode.
  const palette = useSyncExternalStore(
    subscribeToTreemapTheme,
    getTreemapPaletteSnapshot,
    () => fallbackPalette,
  );
  const labelColors = useMemo(
    () =>
      readableLabelColors(
        // A textured fill is read by its base colour.
        nodes.map((node) =>
          node.synthetic === "crypto"
            ? "var(--chart-stone)"
            : node.synthetic === "uncovered"
              ? "var(--muted)"
              : node.color,
        ),
        palette,
      ),
    [nodes, palette],
  );
  return (
    <div className="bg-muted flex h-6 w-full overflow-hidden rounded-lg">
      {nodes.map((node, index) => (
        <div
          key={node.id}
          className="flex h-full items-center overflow-hidden px-2"
          style={{
            flex: `${Math.max(node.percentage, 0.5)} 1 0%`,
            background: node.color,
            boxShadow: index === 0 ? undefined : "inset 2px 0 0 var(--card)",
          }}
          title={`${node.name} · ${numbers.formatPercent(node.percentage / 100, { digits: 1 })}`}
        >
          {node.percentage >= 8 && (
            <span
              className="text-2xs truncate font-bold text-white/95"
              style={{ color: labelColors[index] }}
            >
              {node.name}
            </span>
          )}
        </div>
      ))}
    </div>
  );
}

function taxonomyLens(
  key: string,
  label: string,
  unit: string,
  allocation: TaxonomyAllocation | undefined,
  t: TFunction,
): Lens {
  const displayAllocation = allocation ? localizeAllocation(t, allocation) : undefined;
  return {
    key,
    label,
    unit,
    nodes: buildBreakdownTree(
      displayAllocation?.categories,
      sumOfCategories(allocation),
      (categoryName) => t("common:allocation_other_in_category", { category: categoryName }),
    ),
    allocation,
  };
}

/** Adds the look-through coverage and contributors to a sector or country lens. */
function lookThroughLens(
  lens: Lens,
  exposure: LookThroughExposure | undefined,
  breakdown: ExposureBreakdown | undefined,
  contributors: Map<string, ExposureContributor[]> | undefined,
): Lens {
  return {
    ...lens,
    nodes: withSyntheticRows(lens.nodes),
    lookThrough: exposure && breakdown ? { breakdown, totalValue: exposure.totalValue } : undefined,
    contributors,
  };
}

/** Accounts lens: rows are groups, so the count has to reach through to the accounts. */
function accountsLens(label: string, unit: string, nodes: BreakdownNode[]): Lens {
  return {
    key: "accounts",
    label,
    unit,
    nodes,
    count: nodes.reduce((s, n) => s + (n.children?.length ?? 1), 0),
  };
}

/** Lens-based breakdown of the portfolio: allocation, accounts, sectors, regions, risk, types, currency, custom groups. */
export function PortfolioExplorer({
  allocations,
  holdings,
  accounts,
  accountIds,
  accountValuations,
  exposure,
  currency,
  isLoading,
  onOpenAllocation,
}: PortfolioExplorerProps) {
  const { t } = useTranslation();
  const numbers = useNumberFormatting();
  const [activeKey, setActiveKey] = useState("allocation");
  const [showAll, setShowAll] = useState(false);
  const [expanded, setExpanded] = useState<Set<string>>(new Set());

  const scopedAccounts = useMemo(
    () => (accountIds ? accounts.filter((a) => accountIds.includes(a.id)) : accounts),
    [accounts, accountIds],
  );
  const { data: performance = [] } = useAccountsSimplePerformance(scopedAccounts, {
    enabled: accountValuations === undefined,
  });
  const accountValues = accountValuations ?? performance;

  const lenses = useMemo<Lens[]>(() => {
    const list: Lens[] = [
      taxonomyLens(
        "allocation",
        t("insights:insights.explorer.lens_allocation"),
        t("insights:insights.explorer.unit_categories"),
        allocations?.assetClasses,
        t,
      ),
      accountsLens(
        t("insights:insights.explorer.lens_accounts"),
        t("insights:insights.explorer.unit_accounts"),
        accountTreeWeights(accountValues, scopedAccounts),
      ),
      lookThroughLens(
        taxonomyLens(
          "sectors",
          t("insights:insights.explorer.lens_sectors"),
          t("insights:insights.explorer.unit_sectors"),
          allocations?.sectors,
          t,
        ),
        exposure,
        exposure?.sectors,
        exposure ? contributorsById(exposure.sectors) : undefined,
      ),
      ...(exposure
        ? [
            lookThroughLens(
              {
                key: "countries",
                label: t("insights:insights.explorer.lens_countries"),
                unit: t("insights:insights.explorer.unit_countries"),
                nodes: exposureNodes(exposure.countries, "regions", t),
                allocation: allocations?.regions,
              },
              exposure,
              exposure.countries,
              contributorsById(exposure.countries),
            ),
          ]
        : []),
      lookThroughLens(
        taxonomyLens(
          "regions",
          t("insights:insights.explorer.lens_regions"),
          t("insights:insights.explorer.unit_regions"),
          allocations?.regions,
          t,
        ),
        exposure,
        exposure?.countries,
        exposure ? regionContributors(exposure.countries) : undefined,
      ),
      taxonomyLens(
        "risk",
        t("insights:insights.explorer.lens_risk"),
        t("insights:insights.explorer.unit_levels"),
        allocations?.riskCategory,
        t,
      ),
      taxonomyLens(
        "security",
        t("insights:insights.explorer.lens_security"),
        t("insights:insights.explorer.unit_types"),
        allocations?.securityTypes,
        t,
      ),
      {
        key: "currency",
        label: t("insights:insights.explorer.lens_currency"),
        unit: t("insights:insights.explorer.unit_currencies"),
        nodes: toBreakdownNodes(currencyLensItems(holdings)),
      },
    ];
    // Each custom-group taxonomy becomes its own lens.
    for (const taxonomy of allocations?.customGroups ?? []) {
      if (taxonomy.categories.some((c) => c.value > 0)) {
        list.push(
          taxonomyLens(
            taxonomy.taxonomyId,
            taxonomy.taxonomyName,
            t("insights:insights.explorer.unit_groups"),
            taxonomy,
            t,
          ),
        );
      }
    }
    return list;
  }, [allocations, holdings, scopedAccounts, accountValues, exposure, t]);

  const active = lenses.find((l) => l.key === activeKey) ?? lenses[0];

  function selectLens(key: string) {
    setActiveKey(key);
    setShowAll(false);
    setExpanded(new Set());
  }

  function toggle(id: string) {
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }

  if (isLoading) {
    return (
      <Card className="space-y-4 p-6">
        <Skeleton className="h-8 w-72" />
        <Skeleton className="h-8 w-full" />
        <Skeleton className="h-40 w-full" />
      </Card>
    );
  }

  const total = sumValue(active.nodes);
  const collapsible = realCount(active.nodes) > COLLAPSED_TOP_N + 1;
  const otherLabel = t("insights:insights.explorer.other_units", {
    count: realCount(active.nodes) - COLLAPSED_TOP_N,
  });
  const barWeights = collapsible
    ? collapseWeights(active.nodes, COLLAPSED_TOP_N, otherLabel)
    : active.nodes;
  const listWeights =
    collapsible && !showAll
      ? collapseWeights(active.nodes, COLLAPSED_TOP_N, otherLabel)
      : active.nodes;

  function renderNode(node: BreakdownNode): React.ReactNode[] {
    const hasChildren = !!node.children?.length;
    const isOpen = expanded.has(node.id);
    const isOther = node.id === "__other__";
    const canOpenSheet = !hasChildren && !isOther && !!active.allocation;
    const interactive = hasChildren || canOpenSheet;
    const onActivate = hasChildren
      ? () => toggle(node.id)
      : canOpenSheet
        ? () => {
            if (active.allocation) onOpenAllocation(active.allocation, node.id);
          }
        : undefined;

    const contributors = active.contributors?.get(node.id);
    const row = (
      <div
        key={node.id}
        className={cn(
          "flex items-center gap-2 border-t py-2.5 first:border-t-0",
          interactive &&
            "hover:bg-muted/60 -mx-1.5 cursor-pointer rounded-lg px-1.5 transition-colors",
        )}
        style={{ paddingInlineStart: node.depth ? node.depth * 18 : undefined }}
        onClick={onActivate}
        role={interactive ? "button" : undefined}
        tabIndex={interactive ? 0 : undefined}
        onKeyDown={
          interactive
            ? (e) => {
                if (e.key === "Enter" || e.key === " ") onActivate?.();
              }
            : undefined
        }
      >
        <span className="flex min-w-0 flex-1 items-center gap-2">
          {hasChildren ? (
            <Icons.ChevronRight
              className={cn(
                "text-muted-foreground h-3.5 w-3.5 shrink-0 transition-transform",
                isOpen ? "rotate-90" : "rtl:rotate-180",
              )}
            />
          ) : (
            <span className="w-3.5 shrink-0" />
          )}
          <span
            className={cn(
              "h-3 w-3 shrink-0 rounded-sm",
              node.synthetic === "uncovered" && "ring-muted-foreground/40 ring-1 ring-inset",
            )}
            style={{ background: node.color }}
          />
          <span
            className={cn(
              "truncate text-sm",
              node.depth ? "text-muted-foreground font-medium" : "text-foreground font-semibold",
              (isOther || node.synthetic) && "text-muted-foreground font-medium",
            )}
          >
            {node.name}
          </span>
        </span>
        <span className="text-foreground w-15.5 text-end text-sm font-bold tabular-nums">
          {numbers.formatPercent(node.percentage / 100, { digits: 1 })}
        </span>
        <span className="text-muted-foreground w-21 text-end text-xs tabular-nums">
          <PrivacyAmount value={node.value} currency={currency} />
        </span>
        <span className="text-muted-foreground w-3.5 text-center">
          {canOpenSheet ? <Icons.ChevronRight className="h-3.5 w-3.5 rtl:rotate-180" /> : null}
        </span>
      </div>
    );

    const shown = contributors?.length ? (
      <ContributorsTooltip key={node.id} contributors={contributors} total={node.value}>
        {row}
      </ContributorsTooltip>
    ) : (
      row
    );
    if (hasChildren && isOpen) {
      return [shown, ...(node.children ?? []).flatMap((child) => renderNode(child))];
    }
    return [shown];
  }

  return (
    <div>
      <Card className="overflow-hidden p-0">
        {/* Title and lens switcher; narrow cards give the switcher its own row. */}
        <div className="@container px-6 pt-5 pb-1">
          <div className="flex flex-col gap-3 @[34rem]:flex-row @[34rem]:items-center @[34rem]:gap-4">
            <CardTitle className="text-muted-foreground shrink-0 text-sm font-medium tracking-wider uppercase">
              {t("insights:insights.explorer.breakdown")}
            </CardTitle>
            <LensSwitcher
              lenses={lenses}
              activeKey={active.key}
              onSelect={selectLens}
              aria-label={t("insights:insights.explorer.breakdown")}
              className="w-full @[34rem]:justify-end"
            />
          </div>
        </div>

        {/* Full-width breakdown */}
        <div className="p-6">
          <div className="mb-3.5 flex items-baseline justify-between gap-3.5">
            <span className="text-sm font-bold">{active.label}</span>
            <span className="text-muted-foreground text-xs tabular-nums">
              <PrivacyAmount value={total} currency={currency} /> ·{" "}
              {active.count ?? realCount(active.nodes)} {active.unit}
            </span>
          </div>
          <SegmentedBar nodes={barWeights} />
          {active.lookThrough && (
            <CoverageLine
              breakdown={active.lookThrough.breakdown}
              totalValue={active.lookThrough.totalValue}
            />
          )}
          <div className="mt-4 mb-1 flex items-baseline justify-between">
            <span className="text-muted-foreground text-2xs font-semibold tracking-wider uppercase">
              {collapsible && !showAll
                ? t("insights:insights.explorer.top_units", {
                    count: COLLAPSED_TOP_N,
                  })
                : active.label}
            </span>
            {collapsible && (
              <button
                type="button"
                onClick={() => setShowAll((v) => !v)}
                className="text-muted-foreground hover:text-foreground text-xs font-semibold"
              >
                {showAll
                  ? t("insights:insights.explorer.show_less")
                  : t("insights:insights.explorer.show_all")}
              </button>
            )}
          </div>
          <div>{listWeights.flatMap((node) => renderNode(node))}</div>
        </div>
      </Card>
    </div>
  );
}
