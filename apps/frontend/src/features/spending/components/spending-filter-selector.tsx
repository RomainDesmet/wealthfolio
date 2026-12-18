import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router-dom";

import { useIsMobileViewport } from "@/hooks";
import { cn } from "@/lib/utils";
import { Button, Icons, Separator } from "@wealthfolio/ui";
import { Popover, PopoverContent, PopoverTrigger } from "@wealthfolio/ui/components/ui/popover";
import {
  Sheet,
  SheetContent,
  SheetHeader,
  SheetTitle,
  SheetTrigger,
} from "@wealthfolio/ui/components/ui/sheet";

import { useSpendingFilterOptions } from "../hooks/use-spending-filter-options";
import { useSpendingSettings } from "../hooks/use-spending-settings";
import { useSpendingViewFilter } from "../hooks/use-spending-view-filter";
import {
  isSpendingFilterActive,
  NO_SPENDING_FILTER,
  sameSpendingFilter,
  type SpendingViewFilter,
} from "../lib/spending-filter";
import { SpendingFilterFields } from "./spending-filter-fields";

export const SPENDING_FILTERS_SETTINGS_PATH = "/settings/spending-filters";

/** Name of the active filter: a saved filter it matches, else "Custom filter". */
export function useActiveSpendingFilterLabel(): string | null {
  const { t } = useTranslation();
  const { filter } = useSpendingViewFilter();
  const { settings } = useSpendingSettings();
  if (!isSpendingFilterActive(filter)) return null;
  const saved = settings?.savedFilters?.find((f) => sameSpendingFilter(f, filter));
  return saved?.name ?? t("spending:viewFilters.customFilter");
}

/** Caption for an active filter: "Filter: <saved name>", or "Custom filter". */
export function useActiveSpendingFilterCaption(): string | null {
  const { t } = useTranslation();
  const { filter } = useSpendingViewFilter();
  const { settings } = useSpendingSettings();
  if (!isSpendingFilterActive(filter)) return null;
  const saved = settings?.savedFilters?.find((f) => sameSpendingFilter(f, filter));
  return saved
    ? t("spending:viewFilters.activeHint", { name: saved.name })
    : t("spending:viewFilters.customFilter");
}

/**
 * Toolbar control of the spending views: applies a saved filter in one click,
 * or adjusts the accounts and categories counted right there.
 */
export function SpendingFilterSelector() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const isMobile = useIsMobileViewport();
  const [open, setOpen] = useState(false);
  const { filter, setFilter } = useSpendingViewFilter();
  const { settings } = useSpendingSettings();
  const options = useSpendingFilterOptions();
  const savedFilters = settings?.savedFilters ?? [];
  const active = isSpendingFilterActive(filter);
  const label = useActiveSpendingFilterLabel() ?? t("spending:viewFilters.allSpending");

  const apply = (next: SpendingViewFilter) =>
    setFilter({ accountIds: next.accountIds, categoryIds: next.categoryIds });

  const content = (
    <div className="flex min-h-0 flex-col">
      <div className="space-y-0.5 p-1">
        <div className="text-muted-foreground px-2 pt-1.5 pb-1 text-xs font-medium">
          {t("spending:viewFilters.savedFilters")}
        </div>
        <PresetRow
          label={t("spending:viewFilters.allSpending")}
          icon={<Icons.Wallet className="size-4" />}
          selected={!active}
          onClick={() => apply(NO_SPENDING_FILTER)}
        />
        {savedFilters.map((saved) => (
          <PresetRow
            key={saved.id}
            label={saved.name}
            icon={<Icons.ListFilter className="size-4" />}
            selected={sameSpendingFilter(saved, filter)}
            onClick={() => apply(saved)}
          />
        ))}
      </div>
      <Separator />
      {/* A plain scroller: ScrollArea's content grows to its widest row,
          which would stop long account names from truncating. */}
      <div
        className={cn(
          "min-h-0 overflow-y-auto overscroll-contain p-2",
          isMobile ? "max-h-[50dvh]" : "max-h-[min(26rem,55vh)]",
        )}
      >
        <SpendingFilterFields
          value={filter}
          onChange={apply}
          accounts={options.accounts}
          categories={options.categories}
          tree={options.tree}
          compact
        />
      </div>
      <Separator />
      <div className="p-1">
        <Button
          variant="ghost"
          className="h-auto w-full justify-start gap-2.5 px-3 py-2"
          onClick={() => {
            setOpen(false);
            navigate(SPENDING_FILTERS_SETTINGS_PATH);
          }}
        >
          <Icons.Settings className="size-4" />
          {t("spending:viewFilters.manage")}
        </Button>
      </div>
    </div>
  );

  const trigger = (
    <Button
      variant="secondary"
      size="icon-xs"
      className="overflow-visible! rounded-full max-lg:my-1 max-lg:after:-inset-y-1 pointer-coarse:my-1 pointer-coarse:after:-inset-y-1"
      aria-label={`${t("spending:viewFilters.choose")}: ${label}`}
      aria-expanded={open}
    >
      <span className="relative" aria-hidden="true">
        <Icons.ListFilter className="h-4 w-4" />
        {active && (
          <span className="bg-primary absolute -start-[1.5px] -top-1 h-2 w-2 rounded-full" />
        )}
      </span>
    </Button>
  );

  if (isMobile) {
    return (
      <Sheet open={open} onOpenChange={setOpen}>
        <SheetTrigger render={trigger} />
        <SheetContent side="bottom" className="bg-card mx-1 rounded-t-4xl p-0">
          <SheetHeader className="border-border border-b px-6 py-4">
            <SheetTitle>{t("spending:viewFilters.choose")}</SheetTitle>
          </SheetHeader>
          {content}
        </SheetContent>
      </Sheet>
    );
  }

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger render={trigger} />
      <PopoverContent className="w-80 p-0" align="end" sideOffset={8}>
        {content}
      </PopoverContent>
    </Popover>
  );
}

function PresetRow({
  label,
  icon,
  selected,
  onClick,
}: {
  label: string;
  icon: React.ReactNode;
  selected: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-pressed={selected}
      className="hover:bg-accent hover:text-accent-foreground focus-visible:bg-accent flex w-full items-center gap-2.5 rounded-sm px-2 py-1.5 text-start text-sm outline-none"
    >
      <span className="text-muted-foreground shrink-0">{icon}</span>
      <span className="min-w-0 flex-1 truncate">{label}</span>
      <Icons.Check className={cn("size-4 shrink-0", selected ? "opacity-100" : "opacity-0")} />
    </button>
  );
}
