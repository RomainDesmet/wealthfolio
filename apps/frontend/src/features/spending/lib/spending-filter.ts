import type { BudgetCategoryRow, BudgetGroupRow } from "../types/budget";
import { getActivitySpendingAmount, getVisibleSpendingAmount } from "./constants";
import { UNCATEGORIZED_CATEGORY_ID } from "./insight-projection";

/** Settings page where the saved spending filters are managed. */
export const SPENDING_FILTERS_SETTINGS_PATH = "/settings/spending-filters";

/** Where the active account/category filter of the spending views is kept. */
export const SPENDING_VIEW_FILTER_STORAGE_KEY = "spending-view-filter";

/**
 * Which accounts and spending categories the spending views count. `null`
 * keeps every account (or category), including ones added later. Category ids
 * include their descendants; `UNCATEGORIZED_CATEGORY_ID` keeps uncategorized
 * spend. `hideLinkedRefunds` leaves refunds linked to their purchase out of the
 * lists, the purchase then showing what is left to pay; totals stay the same.
 */
export interface SpendingViewFilter {
  accountIds: string[] | null;
  categoryIds: string[] | null;
  hideLinkedRefunds: boolean;
}

export const NO_SPENDING_FILTER: SpendingViewFilter = {
  accountIds: null,
  categoryIds: null,
  hideLinkedRefunds: false,
};

const idList = (value: unknown): string[] | null =>
  Array.isArray(value) ? value.filter((id): id is string => typeof id === "string") : null;

/** Reads a stored filter, treating anything malformed as "no filter". */
export function normalizeSpendingViewFilter(value: unknown): SpendingViewFilter {
  if (!value || typeof value !== "object") return NO_SPENDING_FILTER;
  const stored = value as Record<string, unknown>;
  return {
    accountIds: idList(stored.accountIds),
    categoryIds: idList(stored.categoryIds),
    hideLinkedRefunds: stored.hideLinkedRefunds === true,
  };
}

export function isSpendingFilterActive(filter: SpendingViewFilter): boolean {
  return filter.accountIds !== null || filter.categoryIds !== null || filter.hideLinkedRefunds;
}

/** Report/insight request fields for a filter, left out when everything counts. */
export function spendingFilterRequest(filter: SpendingViewFilter): {
  accountIds?: string[];
  categoryIds?: string[];
} {
  return {
    ...(filter.accountIds ? { accountIds: filter.accountIds } : {}),
    ...(filter.categoryIds ? { categoryIds: filter.categoryIds } : {}),
  };
}

/**
 * Cash-activity list/search fields for a filter: its accounts, and its
 * categories as `spendingCategoryIds` so each row's visible spending holds
 * only the selected split lines.
 */
export function cashActivityFilterFields(filter: SpendingViewFilter): {
  accountIds?: string[];
  spendingCategoryIds?: string[];
} {
  return {
    ...(filter.accountIds ? { accountIds: filter.accountIds } : {}),
    ...(filter.categoryIds ? { spendingCategoryIds: filter.categoryIds } : {}),
  };
}

function sameIds(a: string[] | null, b: string[] | null): boolean {
  if (a === null || b === null) return a === b;
  if (a.length !== b.length) return false;
  const set = new Set(a);
  return b.every((id) => set.has(id));
}

export function sameSpendingFilter(a: SpendingViewFilter, b: SpendingViewFilter): boolean {
  return (
    sameIds(a.accountIds, b.accountIds) &&
    sameIds(a.categoryIds, b.categoryIds) &&
    a.hideLinkedRefunds === b.hideLinkedRefunds
  );
}

/** Toggles one account; selecting every account again means "all" (`null`). */
export function toggleAccountSelection(
  selection: string[] | null,
  accountId: string,
  allAccountIds: string[],
): string[] | null {
  const current = selection ?? allAccountIds;
  const next = current.includes(accountId)
    ? current.filter((id) => id !== accountId)
    : [...current, accountId];
  return allAccountIds.every((id) => next.includes(id)) ? null : next;
}

// ─── Category tree selection ────────────────────────────────────────────────

export interface CategoryTree {
  roots: string[];
  children: Map<string, string[]>;
  parent: Map<string, string | null>;
}

/**
 * Builds the selection tree from taxonomy categories (kept in their given
 * order), with the uncategorized bucket as a last root.
 */
export function buildCategoryTree(
  categories: { id: string; parentId?: string | null }[],
): CategoryTree {
  const ids = new Set(categories.map((c) => c.id));
  const roots: string[] = [];
  const children = new Map<string, string[]>();
  const parent = new Map<string, string | null>();
  for (const category of categories) {
    const parentId =
      category.parentId && ids.has(category.parentId) && category.parentId !== category.id
        ? category.parentId
        : null;
    parent.set(category.id, parentId);
    if (parentId) children.set(parentId, [...(children.get(parentId) ?? []), category.id]);
    else roots.push(category.id);
  }
  roots.push(UNCATEGORIZED_CATEGORY_ID);
  parent.set(UNCATEGORIZED_CATEGORY_ID, null);
  return { roots, children, parent };
}

function descendants(id: string, tree: CategoryTree, out: string[] = []): string[] {
  for (const child of tree.children.get(id) ?? []) {
    // A corrupted taxonomy could loop; never visit a node twice.
    if (out.includes(child)) continue;
    out.push(child);
    descendants(child, tree, out);
  }
  return out;
}

function ancestors(id: string, tree: CategoryTree): string[] {
  const out: string[] = [];
  let current = tree.parent.get(id) ?? null;
  while (current && !out.includes(current)) {
    out.push(current);
    current = tree.parent.get(current) ?? null;
  }
  return out;
}

/** Every category counted by a selection: the selected ids and their descendants. */
export function expandCategorySelection(selection: string[], tree: CategoryTree): Set<string> {
  const expanded = new Set<string>();
  for (const id of selection) {
    expanded.add(id);
    for (const child of descendants(id, tree)) expanded.add(child);
  }
  return expanded;
}

/**
 * The tree nodes shown as checked: every node of a selected subtree, and a
 * parent whose children are all checked.
 */
export function checkedCategories(selection: string[] | null, tree: CategoryTree): Set<string> {
  if (selection === null) return new Set(tree.parent.keys());
  const checked = new Set(
    [...expandCategorySelection(selection, tree)].filter((id) => tree.parent.has(id)),
  );
  const settle = (id: string): boolean => {
    const kids = tree.children.get(id) ?? [];
    if (checked.has(id)) return true;
    if (kids.length === 0) return false;
    const all = kids.map(settle).every(Boolean);
    if (all) checked.add(id);
    return all;
  };
  tree.roots.forEach(settle);
  return checked;
}

export type CategoryCheckState = "checked" | "indeterminate" | "unchecked";

export function categoryCheckState(
  id: string,
  checked: Set<string>,
  tree: CategoryTree,
): CategoryCheckState {
  if (checked.has(id)) return "checked";
  return descendants(id, tree).some((child) => checked.has(child)) ? "indeterminate" : "unchecked";
}

/** The top-most categories a selection leaves out (a left-out parent hides its children). */
export function uncheckedCategoryTops(selection: string[] | null, tree: CategoryTree): string[] {
  if (selection === null) return [];
  const checked = checkedCategories(selection, tree);
  const out: string[] = [];
  const visit = (id: string) => {
    const state = categoryCheckState(id, checked, tree);
    if (state === "unchecked") out.push(id);
    else if (state === "indeterminate") (tree.children.get(id) ?? []).forEach(visit);
  };
  tree.roots.forEach(visit);
  return out;
}

/** The shortest selection for a set of checked nodes; `null` when all are checked. */
export function compactCategorySelection(
  checked: Set<string>,
  tree: CategoryTree,
): string[] | null {
  if (tree.roots.every((id) => checked.has(id))) return null;
  const out: string[] = [];
  const visit = (id: string) => {
    if (checked.has(id)) out.push(id);
    else (tree.children.get(id) ?? []).forEach(visit);
  };
  tree.roots.forEach(visit);
  return out;
}

/**
 * Checks or unchecks a category with its whole subtree. A parent follows its
 * children: it is checked once they all are, and unchecked with any of them.
 */
export function toggleCategorySelection(
  selection: string[] | null,
  id: string,
  tree: CategoryTree,
): string[] | null {
  const checked = checkedCategories(selection, tree);
  const subtree = [id, ...descendants(id, tree)];
  if (checked.has(id)) {
    for (const node of [...subtree, ...ancestors(id, tree)]) checked.delete(node);
  } else {
    for (const node of subtree) checked.add(node);
    for (const ancestor of ancestors(id, tree)) {
      if ((tree.children.get(ancestor) ?? []).every((child) => checked.has(child))) {
        checked.add(ancestor);
      } else break;
    }
  }
  return compactCategorySelection(checked, tree);
}

type FilterableActivity = Parameters<typeof getVisibleSpendingAmount>[0] & { accountId: string };

/**
 * Scopes listed rows like the reports: rows of other accounts leave, and so
 * do spending rows with nothing left in the categories. Rows must come from a
 * list or search narrowed by the same categories (`spendingCategoryIds`) so
 * their `visibleSpendingAmount` holds only the selected split lines. Income and
 * transfers stay, as the category selection only narrows spending.
 */
export function filterActivitiesForView<T extends FilterableActivity>(
  activities: T[],
  filter: SpendingViewFilter,
  accountTypeById: Map<string, string>,
): T[] {
  const accountIds = filter.accountIds ? new Set(filter.accountIds) : null;
  if (!accountIds && filter.categoryIds === null) return activities;
  return activities.filter((activity) => {
    if (accountIds && !accountIds.has(activity.accountId)) return false;
    if (filter.categoryIds === null) return true;
    const accountType = accountTypeById.get(activity.accountId);
    if (getActivitySpendingAmount(activity, accountType) === 0) return true;
    // An emptied selection counts no spending at all, like the reports.
    return filter.categoryIds.length > 0 && getVisibleSpendingAmount(activity, accountType) !== 0;
  });
}

/**
 * Drops ids that no longer exist (a deleted account, a merged or deleted
 * category) from a filter. A list left empty that way counts everything
 * again rather than showing nothing. Only call it once the options loaded.
 */
export function sanitizeSpendingFilter(
  filter: SpendingViewFilter,
  knownAccountIds: Set<string>,
  tree: CategoryTree,
): SpendingViewFilter {
  const keep = (ids: string[] | null, known: (id: string) => boolean) => {
    if (ids === null || ids.every(known)) return ids;
    const kept = ids.filter(known);
    return kept.length === 0 ? null : kept;
  };
  const accountIds = keep(filter.accountIds, (id) => knownAccountIds.has(id));
  const categoryIds = keep(filter.categoryIds, (id) => tree.parent.has(id));
  return accountIds === filter.accountIds && categoryIds === filter.categoryIds
    ? filter
    : { ...filter, accountIds, categoryIds };
}

/** Whether a filter counts uncategorized spend. */
export function countsUncategorized(filter: SpendingViewFilter): boolean {
  return filter.categoryIds === null || filter.categoryIds.includes(UNCATEGORIZED_CATEGORY_ID);
}

/**
 * The month budget seen through a category selection, like the server's
 * insight: a category's target counts only when the whole category is
 * selected (a partly selected one's target also covers what is left out), and
 * a group keeps its buffer only while it lists a selected category. Without a
 * selection, the plan's spending total and every category.
 */
export function budgetForSelection(
  groupRows: BudgetGroupRow[],
  spendingPlanned: number,
  categoryIds: string[] | null,
  tree: CategoryTree,
  spendingTaxonomyId: string,
): { target: number; allocations: BudgetCategoryRow[] } {
  if (categoryIds === null) {
    return { target: spendingPlanned, allocations: groupRows.flatMap((row) => row.categories) };
  }
  // The same reading as the server: a category is whole when it is selected
  // itself (or through a parent), touched when any of its subtree is.
  const counted = expandCategorySelection(categoryIds, tree);
  const touches = (id: string) =>
    counted.has(id) || descendants(id, tree).some((child) => counted.has(child));
  let target = 0;
  const allocations: BudgetCategoryRow[] = [];
  for (const row of groupRows) {
    const touched = row.categories.filter(
      (c) => c.taxonomyId === spendingTaxonomyId && touches(c.categoryId),
    );
    if (touched.length === 0) continue;
    target += row.buffer;
    for (const category of touched) {
      if (!counted.has(category.categoryId)) continue;
      target += category.target;
      allocations.push(category);
    }
  }
  return { target, allocations };
}
