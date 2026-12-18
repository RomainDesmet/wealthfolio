import { useState } from "react";
import { useTranslation } from "react-i18next";

import { cn } from "@/lib/utils";
import { Button, Checkbox, Icons, Switch } from "@wealthfolio/ui";

import type {
  SpendingFilterAccountOption,
  SpendingFilterCategoryOption,
} from "../hooks/use-spending-filter-options";
import {
  categoryCheckState,
  checkedCategories,
  toggleAccountSelection,
  toggleCategorySelection,
  type CategoryTree,
  type SpendingViewFilter,
} from "../lib/spending-filter";

interface SpendingFilterFieldsProps {
  value: SpendingViewFilter;
  onChange: (next: SpendingViewFilter) => void;
  accounts: SpendingFilterAccountOption[];
  categories: Map<string, SpendingFilterCategoryOption>;
  tree: CategoryTree;
  /** Tighter rows for the toolbar popover. */
  compact?: boolean;
}

/**
 * The two whitelists of a spending filter — tracked accounts, and the spending
 * category tree where a parent checks or clears its whole subtree — and
 * whether linked refunds are listed.
 */
export function SpendingFilterFields({
  value,
  onChange,
  accounts,
  categories,
  tree,
  compact = false,
}: SpendingFilterFieldsProps) {
  const { t } = useTranslation();
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set());
  const checked = checkedCategories(value.categoryIds, tree);
  const allAccountIds = accounts.map((account) => account.id);
  const rowClass = cn(
    "hover:bg-muted/40 flex min-w-0 cursor-pointer items-center gap-2.5 rounded-sm",
    compact ? "px-2 py-1.5" : "px-3 py-2",
  );

  const toggleExpanded = (id: string) =>
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  const renderCategory = (id: string, depth: number) => {
    const category = categories.get(id);
    if (!category) return null;
    const children = tree.children.get(id) ?? [];
    const state = categoryCheckState(id, checked, tree);
    const isOpen = expanded.has(id);
    return (
      <li key={id}>
        <div className="flex items-center" style={{ paddingInlineStart: depth * 20 }}>
          <label className={cn(rowClass, "flex-1")}>
            <Checkbox
              checked={state === "checked"}
              indeterminate={state === "indeterminate"}
              onCheckedChange={() =>
                onChange({
                  ...value,
                  categoryIds: toggleCategorySelection(value.categoryIds, id, tree),
                })
              }
            />
            <span
              aria-hidden
              className={cn(
                "size-2 shrink-0 rounded-full",
                !category.color && "bg-muted-foreground/50",
              )}
              style={category.color ? { backgroundColor: category.color } : undefined}
            />
            <span className="min-w-0 flex-1 truncate text-sm">{category.name}</span>
          </label>
          {children.length > 0 && (
            <Button
              type="button"
              variant="ghost"
              size="icon-xs"
              aria-expanded={isOpen}
              aria-label={t(
                isOpen
                  ? "spending:viewFilters.collapseCategory"
                  : "spending:viewFilters.expandCategory",
                { name: category.name },
              )}
              onClick={() => toggleExpanded(id)}
            >
              <Icons.ChevronDown
                className={cn(
                  "size-3.5 transition-transform",
                  !isOpen && "-rotate-90 rtl:rotate-90",
                )}
              />
            </Button>
          )}
        </div>
        {children.length > 0 && isOpen && (
          <ul>{children.map((child) => renderCategory(child, depth + 1))}</ul>
        )}
      </li>
    );
  };

  return (
    <div className={cn("space-y-4", compact && "space-y-3")}>
      <section className="space-y-1.5">
        <SectionHeader
          title={t("spending:viewFilters.accounts")}
          summary={
            value.accountIds === null
              ? t("spending:viewFilters.allSelected")
              : t("spending:viewFilters.selectedCount", {
                  count: value.accountIds.filter((id) => allAccountIds.includes(id)).length,
                  total: allAccountIds.length,
                })
          }
          onSelectAll={() => onChange({ ...value, accountIds: null })}
          onClear={() => onChange({ ...value, accountIds: [] })}
        />
        {accounts.length === 0 ? (
          <p className="text-muted-foreground px-2 text-sm">
            {t("spending:viewFilters.noAccounts")}
          </p>
        ) : (
          <ul>
            {accounts.map((account) => (
              <li key={account.id}>
                <label className={rowClass}>
                  <Checkbox
                    checked={value.accountIds === null || value.accountIds.includes(account.id)}
                    onCheckedChange={() =>
                      onChange({
                        ...value,
                        accountIds: toggleAccountSelection(
                          value.accountIds,
                          account.id,
                          allAccountIds,
                        ),
                      })
                    }
                  />
                  <span className="min-w-0 flex-1 truncate text-sm">{account.name}</span>
                  <span className="text-muted-foreground shrink-0 text-xs">{account.currency}</span>
                </label>
              </li>
            ))}
          </ul>
        )}
      </section>

      <section className="space-y-1.5">
        <SectionHeader
          title={t("spending:viewFilters.categories")}
          summary={
            value.categoryIds === null
              ? t("spending:viewFilters.allSelected")
              : t("spending:viewFilters.someSelected")
          }
          onSelectAll={() => onChange({ ...value, categoryIds: null })}
          onClear={() => onChange({ ...value, categoryIds: [] })}
        />
        <ul>{tree.roots.map((id) => renderCategory(id, 0))}</ul>
      </section>

      <section>
        <label
          className={cn(
            "hover:bg-muted/40 flex cursor-pointer items-start gap-3 rounded-sm",
            compact ? "px-2 py-1.5" : "px-3 py-2",
          )}
        >
          <span className="grid min-w-0 flex-1 gap-0.5">
            <span className="text-sm font-medium">
              {t("spending:viewFilters.hideLinkedRefunds")}
            </span>
            <span className="text-muted-foreground text-xs">
              {t("spending:viewFilters.hideLinkedRefundsHint")}
            </span>
          </span>
          <Switch
            className="mt-0.5 shrink-0"
            checked={value.hideLinkedRefunds}
            onCheckedChange={(checked) => onChange({ ...value, hideLinkedRefunds: checked })}
          />
        </label>
      </section>
    </div>
  );
}

function SectionHeader({
  title,
  summary,
  onSelectAll,
  onClear,
}: {
  title: string;
  summary: string;
  onSelectAll: () => void;
  onClear: () => void;
}) {
  const { t } = useTranslation();
  return (
    <div className="flex items-center justify-between gap-2 px-2">
      <div className="min-w-0">
        <span className="text-sm font-medium">{title}</span>
        <span className="text-muted-foreground ms-2 text-xs">{summary}</span>
      </div>
      <div className="flex shrink-0 items-center gap-1">
        <Button
          type="button"
          variant="link"
          size="xs"
          className="h-auto px-1"
          onClick={onSelectAll}
        >
          {t("spending:viewFilters.selectAll")}
        </Button>
        <Button type="button" variant="link" size="xs" className="h-auto px-1" onClick={onClear}>
          {t("spending:viewFilters.selectNone")}
        </Button>
      </div>
    </div>
  );
}
