import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate } from "react-router-dom";
import { toast } from "sonner";

import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@wealthfolio/ui/components/ui/alert-dialog";
import { Alert, AlertDescription } from "@wealthfolio/ui/components/ui/alert";
import { Avatar, AvatarFallback } from "@wealthfolio/ui/components/ui/avatar";
import { cardSurfaceClassName } from "@wealthfolio/ui/components/ui/card";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@wealthfolio/ui/components/ui/dialog";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@wealthfolio/ui/components/ui/dropdown-menu";
import { Input } from "@wealthfolio/ui/components/ui/input";
import { Label } from "@wealthfolio/ui/components/ui/label";
import {
  Button,
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
  Icons,
  Separator,
  Skeleton,
} from "@wealthfolio/ui";

import { getSpendingSettings } from "@/features/spending/adapters/settings";
import { SpendingFilterFields } from "@/features/spending/components/spending-filter-fields";
import {
  useSpendingFilterOptions,
  type SpendingFilterAccountOption,
  type SpendingFilterCategoryOption,
} from "@/features/spending/hooks/use-spending-filter-options";
import {
  useSpendingSettings,
  useSpendingSettingsMutation,
} from "@/features/spending/hooks/use-spending-settings";
import {
  useSavedSpendingFilters,
  useSpendingViewFilter,
} from "@/features/spending/hooks/use-spending-view-filter";
import {
  NO_SPENDING_FILTER,
  uncheckedCategoryTops,
  type CategoryTree,
  type SpendingViewFilter,
} from "@/features/spending/lib/spending-filter";
import type { SpendingSavedFilter } from "@/features/spending/types";
import { generateId } from "@/lib/id";
import { QueryKeys } from "@/lib/query-keys";
import { cn } from "@/lib/utils";

import { SettingsHeader } from "../settings-header";

/** Matches the backend limit on saved filter names. */
const NAME_MAX_LENGTH = 80;

export default function SpendingFiltersPage() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const { isEnabled, isLoading } = useSpendingSettings();
  const mutation = useSpendingSettingsMutation({ silent: true });
  const options = useSpendingFilterOptions();
  const { setFilter } = useSpendingViewFilter();
  const filters = useSavedSpendingFilters();

  const [open, setOpen] = useState(false);
  // A fresh form on every open, even for the same filter or a new one again.
  const [dialogSession, setDialogSession] = useState(0);
  const openDialog = (filter: SpendingSavedFilter | null) => {
    setEditing(filter);
    setDialogSession((n) => n + 1);
    setOpen(true);
  };
  const [editing, setEditing] = useState<SpendingSavedFilter | null>(null);
  const [deleting, setDeleting] = useState<SpendingSavedFilter | null>(null);

  const queryClient = useQueryClient();
  // Each change applies to the list as stored now, not as cached: a filter
  // added meanwhile elsewhere (an MCP tool) must not vanish on this save.
  const saveFilters = async (
    update: (current: SpendingSavedFilter[]) => SpendingSavedFilter[],
    successMessage: string,
  ) => {
    try {
      const fresh = await queryClient.fetchQuery({
        queryKey: [QueryKeys.SPENDING_SETTINGS],
        queryFn: getSpendingSettings,
        staleTime: 0,
      });
      const next = update((fresh.savedFilters ?? []).map(options.sanitize));
      await mutation.mutateAsync({ savedFilters: next });
      toast.success(successMessage);
      return true;
    } catch {
      toast.error(t("spending:viewFilters.saveFailed"));
      return false;
    }
  };

  const handleSave = async (name: string, selection: SpendingViewFilter) => {
    const editingId = editing?.id;
    const update = (current: SpendingSavedFilter[]) =>
      editingId
        ? current.map((f) => (f.id === editingId ? { ...f, name, ...selection } : f))
        : [...current, { id: generateId("filter"), name, ...selection }];
    if (await saveFilters(update, t("spending:viewFilters.saved", { name }))) setOpen(false);
  };

  const handleDelete = async () => {
    if (!deleting) return;
    const { id, name } = deleting;
    if (
      await saveFilters(
        (current) => current.filter((f) => f.id !== id),
        t("spending:viewFilters.deleted", { name }),
      )
    ) {
      setDeleting(null);
    }
  };

  const applyFilter = (saved: SpendingSavedFilter) => {
    setFilter({
      accountIds: saved.accountIds,
      categoryIds: saved.categoryIds,
      hideLinkedRefunds: saved.hideLinkedRefunds,
    });
    navigate("/dashboard?tab=spending");
  };

  const openCreate = () => openDialog(null);

  if (isLoading || options.isLoading) {
    return (
      <div className="space-y-2">
        <Skeleton className="h-12" />
        <Skeleton className="h-12" />
      </div>
    );
  }

  return (
    <>
      <div className="space-y-6">
        <SettingsHeader
          heading={t("settings:nav.items.spending_filters")}
          text={t("spending:viewFilters.pageDescription")}
          actionsInline
        >
          <>
            <Button
              size="icon"
              className="sm:hidden"
              onClick={openCreate}
              aria-label={t("spending:viewFilters.add")}
            >
              <Icons.Plus className="h-4 w-4" />
            </Button>
            <Button size="sm" className="hidden sm:inline-flex" onClick={openCreate}>
              <Icons.Plus className="me-2 h-4 w-4" />
              {t("spending:viewFilters.add")}
            </Button>
          </>
        </SettingsHeader>
        <Separator />

        {!isEnabled && (
          <Alert variant="warning">
            <Icons.AlertTriangle className="size-4" />
            <AlertDescription>
              {t("spending:viewFilters.trackingDisabled")}{" "}
              <Link to="/settings/spending" className="font-medium underline underline-offset-4">
                {t("settings:nav.items.spending")}
              </Link>
            </AlertDescription>
          </Alert>
        )}

        {filters.length === 0 ? (
          <Empty>
            <EmptyHeader>
              <EmptyMedia variant="icon">
                <Icons.ListFilter />
              </EmptyMedia>
              <EmptyTitle>{t("spending:viewFilters.emptyTitle")}</EmptyTitle>
              <EmptyDescription>{t("spending:viewFilters.emptyDescription")}</EmptyDescription>
            </EmptyHeader>
            <EmptyContent>
              <Button onClick={openCreate}>
                <Icons.Plus className="me-2 h-4 w-4" />
                {t("spending:viewFilters.addFirst")}
              </Button>
            </EmptyContent>
          </Empty>
        ) : (
          <div className={cn(cardSurfaceClassName, "divide-border divide-y")}>
            {filters.map((saved) => (
              <div key={saved.id} className="flex items-center justify-between gap-3 p-4">
                <div className="flex min-w-0 items-center gap-3">
                  <Avatar className="h-10 w-10 rounded-lg">
                    <AvatarFallback className="bg-primary/10 rounded-lg">
                      <Icons.ListFilter className="text-primary h-5 w-5" />
                    </AvatarFallback>
                  </Avatar>
                  <div className="grid min-w-0 gap-1">
                    <span className="truncate font-semibold">{saved.name}</span>
                    <FilterSummary
                      filter={saved}
                      accounts={options.accounts}
                      categories={options.categories}
                      tree={options.tree}
                    />
                  </div>
                </div>

                <DropdownMenu>
                  <DropdownMenuTrigger
                    render={<Button variant="ghost" size="icon-xs" />}
                    aria-label={t("spending:viewFilters.operations", { name: saved.name })}
                  >
                    <Icons.MoreVertical className="h-4 w-4" />
                  </DropdownMenuTrigger>
                  <DropdownMenuContent align="end">
                    <DropdownMenuItem onClick={() => applyFilter(saved)}>
                      {t("spending:viewFilters.apply")}
                    </DropdownMenuItem>
                    <DropdownMenuItem onClick={() => openDialog(saved)}>
                      {t("common:edit")}
                    </DropdownMenuItem>
                    <DropdownMenuSeparator />
                    <DropdownMenuItem
                      className="text-destructive focus:text-destructive flex cursor-pointer items-center"
                      onClick={() => setDeleting(saved)}
                    >
                      {t("common:delete")}
                    </DropdownMenuItem>
                  </DropdownMenuContent>
                </DropdownMenu>
              </div>
            ))}
          </div>
        )}
      </div>

      <FilterDialog
        key={dialogSession}
        open={open}
        filter={editing}
        accounts={options.accounts}
        categories={options.categories}
        tree={options.tree}
        onClose={() => setOpen(false)}
        onSave={(name, selection) => void handleSave(name, selection)}
        isSaving={mutation.isPending}
      />

      <AlertDialog open={deleting !== null} onOpenChange={(value) => !value && setDeleting(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{t("spending:viewFilters.deleteTitle")}</AlertDialogTitle>
            <AlertDialogDescription>
              {t("spending:viewFilters.deleteDescription", { name: deleting?.name ?? "" })}
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel disabled={mutation.isPending}>
              {t("common:cancel")}
            </AlertDialogCancel>
            <AlertDialogAction
              variant="destructive"
              disabled={mutation.isPending}
              onClick={() => void handleDelete()}
            >
              <Icons.Trash className="me-2 h-4 w-4" />
              {t("common:delete")}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}

function FilterSummary({
  filter,
  accounts,
  categories,
  tree,
}: {
  filter: SpendingViewFilter;
  accounts: SpendingFilterAccountOption[];
  categories: Map<string, SpendingFilterCategoryOption>;
  tree: CategoryTree;
}) {
  const { t } = useTranslation();
  const accountText =
    filter.accountIds === null
      ? t("spending:viewFilters.allAccounts")
      : t("spending:viewFilters.accountCount", {
          count: filter.accountIds.filter((id) => accounts.some((a) => a.id === id)).length,
        });
  // Name whichever side is shorter: what the filter keeps, or what it leaves out.
  const nameOf = (ids: string[]) =>
    ids.map((id) => categories.get(id)?.name).filter((name): name is string => !!name);
  const kept = nameOf((filter.categoryIds ?? []).filter((id) => tree.parent.has(id)));
  const left = nameOf(uncheckedCategoryTops(filter.categoryIds, tree));
  const categoryText =
    filter.categoryIds === null || left.length === 0
      ? t("spending:viewFilters.allCategories")
      : kept.length === 0
        ? t("spending:viewFilters.noCategory")
        : left.length < kept.length
          ? t("spending:viewFilters.allExcept", { names: left.join(", ") })
          : kept.join(", ");
  return (
    <div className="text-muted-foreground flex min-w-0 items-center gap-1.5 text-sm">
      <span className="shrink-0">{accountText}</span>
      <span>·</span>
      <span className="truncate" title={categoryText}>
        {categoryText}
      </span>
      {filter.hideLinkedRefunds && (
        <>
          <span>·</span>
          <span className="shrink-0">{t("spending:viewFilters.linkedRefundsHidden")}</span>
        </>
      )}
    </div>
  );
}

interface FilterDialogProps {
  open: boolean;
  filter: SpendingSavedFilter | null;
  accounts: SpendingFilterAccountOption[];
  categories: Map<string, SpendingFilterCategoryOption>;
  tree: CategoryTree;
  onClose: () => void;
  onSave: (name: string, selection: SpendingViewFilter) => void;
  isSaving: boolean;
}

function FilterDialog({
  open,
  filter,
  accounts,
  categories,
  tree,
  onClose,
  onSave,
  isSaving,
}: FilterDialogProps) {
  const { t } = useTranslation();
  const [name, setName] = useState(filter?.name ?? "");
  const [selection, setSelection] = useState<SpendingViewFilter>(
    filter
      ? {
          accountIds: filter.accountIds,
          categoryIds: filter.categoryIds,
          hideLinkedRefunds: filter.hideLinkedRefunds,
        }
      : NO_SPENDING_FILTER,
  );
  const trimmed = name.trim();
  const emptyAccounts = selection.accountIds?.length === 0;
  const emptyCategories = selection.categoryIds?.length === 0;
  const canSave = trimmed.length > 0 && !emptyAccounts && !emptyCategories;

  return (
    <Dialog open={open} onOpenChange={(value) => !value && onClose()}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>
            {filter ? t("spending:viewFilters.editTitle") : t("spending:viewFilters.newTitle")}
          </DialogTitle>
          <DialogDescription>{t("spending:viewFilters.dialogDescription")}</DialogDescription>
        </DialogHeader>

        <div className="space-y-4 py-2">
          <div className="space-y-1">
            <Label htmlFor="spending-filter-name">{t("spending:viewFilters.nameLabel")}</Label>
            <Input
              id="spending-filter-name"
              value={name}
              maxLength={NAME_MAX_LENGTH}
              onChange={(e) => setName(e.target.value)}
              placeholder={t("spending:viewFilters.namePlaceholder")}
            />
          </div>

          <div className="max-h-[50vh] overflow-y-auto overscroll-contain rounded-md border p-2">
            <SpendingFilterFields
              value={selection}
              onChange={setSelection}
              accounts={accounts}
              categories={categories}
              tree={tree}
            />
          </div>
          {(emptyAccounts || emptyCategories) && (
            <p className="text-destructive text-xs">
              {emptyAccounts
                ? t("spending:viewFilters.selectOneAccount")
                : t("spending:viewFilters.selectOneCategory")}
            </p>
          )}
        </div>

        <DialogFooter>
          <Button variant="outline" onClick={onClose}>
            {t("common:cancel")}
          </Button>
          <Button
            onClick={() => canSave && onSave(trimmed, selection)}
            disabled={!canSave || isSaving}
          >
            {isSaving ? t("spending:viewFilters.saving") : t("common:save")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
