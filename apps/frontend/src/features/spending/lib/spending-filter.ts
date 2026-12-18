import { getActivitySpendingAmount } from "./constants";
import { UNCATEGORIZED_CATEGORY_ID } from "./insight-projection";

/** Where the active account/category filter of the spending views is kept. */
export const SPENDING_VIEW_FILTER_STORAGE_KEY = "spending-view-filter";

/**
 * Which accounts and spending categories the spending views count. `null`
 * keeps every account (or category), including ones added later. Category ids
 * include their descendants; `UNCATEGORIZED_CATEGORY_ID` keeps uncategorized
 * spend.
 */
export interface SpendingViewFilter {
  accountIds: string[] | null;
  categoryIds: string[] | null;
}

export const NO_SPENDING_FILTER: SpendingViewFilter = { accountIds: null, categoryIds: null };

const idList = (value: unknown): string[] | null =>
  Array.isArray(value) ? value.filter((id): id is string => typeof id === "string") : null;

/** Reads a stored filter, treating anything malformed as "no filter". */
export function normalizeSpendingViewFilter(value: unknown): SpendingViewFilter {
  if (!value || typeof value !== "object") return NO_SPENDING_FILTER;
  const stored = value as Record<string, unknown>;
  return { accountIds: idList(stored.accountIds), categoryIds: idList(stored.categoryIds) };
}

export function isSpendingFilterActive(filter: SpendingViewFilter): boolean {
  return filter.accountIds !== null || filter.categoryIds !== null;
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

function sameIds(a: string[] | null, b: string[] | null): boolean {
  if (a === null || b === null) return a === b;
  if (a.length !== b.length) return false;
  const set = new Set(a);
  return b.every((id) => set.has(id));
}

export function sameSpendingFilter(a: SpendingViewFilter, b: SpendingViewFilter): boolean {
  return sameIds(a.accountIds, b.accountIds) && sameIds(a.categoryIds, b.categoryIds);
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

/**
 * Whether a row's spending falls in the category selection: one of its
 * spending categories (split lines first, else its assignment) is counted, or
 * it has none and uncategorized spend is.
 */
export function activityInCategorySelection(
  activity: {
    assignments?: { taxonomyId: string; categoryId: string }[];
    splits?: { taxonomyId: string; categoryId: string }[];
  },
  counted: Set<string>,
  spendingTaxonomyId: string,
): boolean {
  const splitIds = (activity.splits ?? [])
    .filter((split) => split.taxonomyId === spendingTaxonomyId)
    .map((split) => split.categoryId);
  const ids =
    splitIds.length > 0
      ? splitIds
      : (activity.assignments ?? [])
          .filter((assignment) => assignment.taxonomyId === spendingTaxonomyId)
          .map((assignment) => assignment.categoryId);
  if (ids.length === 0) return counted.has(UNCATEGORIZED_CATEGORY_ID);
  return ids.some((id) => counted.has(id));
}

type FilterableActivity = Parameters<typeof getActivitySpendingAmount>[0] &
  Parameters<typeof activityInCategorySelection>[0] & { accountId: string };

/**
 * Scopes listed rows like the reports: rows of other accounts leave, and so
 * do spending rows outside the categories. Income and transfers stay, as the
 * category selection only narrows spending.
 */
export function filterActivitiesForView<T extends FilterableActivity>(
  activities: T[],
  filter: SpendingViewFilter,
  tree: CategoryTree,
  accountTypeById: Map<string, string>,
  spendingTaxonomyId: string,
): T[] {
  const accountIds = filter.accountIds ? new Set(filter.accountIds) : null;
  const counted = filter.categoryIds ? expandCategorySelection(filter.categoryIds, tree) : null;
  if (!accountIds && !counted) return activities;
  return activities.filter(
    (activity) =>
      (!accountIds || accountIds.has(activity.accountId)) &&
      (!counted ||
        getActivitySpendingAmount(activity, accountTypeById.get(activity.accountId)) === 0 ||
        activityInCategorySelection(activity, counted, spendingTaxonomyId)),
  );
}
