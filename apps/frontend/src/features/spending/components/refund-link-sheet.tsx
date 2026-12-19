import { activityTexts } from "@/lib/activity-utils";
import { getCategoryLabel } from "@/lib/taxonomy-labels";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { useDebouncedValue } from "@/hooks/use-debounced-value";
import { useIsMobileViewport } from "@/hooks/use-platform";
import type { TaxonomyCategory } from "@/lib/types";
import { cn } from "@/lib/utils";
import {
  Button,
  Checkbox,
  Icons,
  Input,
  PrivacyAmount,
  Sheet,
  SheetContent,
  SheetDescription,
  SheetFooter,
  SheetHeader,
  SheetTitle,
  Skeleton,
  Spinner,
  useDateFormatting,
} from "@wealthfolio/ui";

import { useLinkRefund, useRefundLinkCandidates } from "../hooks/use-refund-links";
import type { CashActivity } from "../types/cash-activity";
import type { RefundLinkCandidate } from "../types/refund-link";
import { CategoryIconTile } from "./category-chips";

/** Matches the server's limit on a refund's purchases. */
export const MAX_REFUND_PURCHASES = 20;

interface RefundLinkSheetProps {
  /** The refund to link; the sheet is open while it is set. */
  refund: CashActivity | null;
  onClose: () => void;
  accountName: (accountId: string) => string | undefined;
  categories: Map<string, TaxonomyCategory>;
  appTimezone?: string;
}

/**
 * Picks the purchase (or purchases) a refund pays back. Offers the best
 * matches first — the same merchant, an amount at or just above the refund's,
 * recent, same account — and searches older ones by their label.
 */
export function RefundLinkSheet(props: RefundLinkSheetProps) {
  const isMobile = useIsMobileViewport();
  const { refund, onClose } = props;
  // The last refund stays rendered while the sheet slides out, and each
  // opening starts a fresh picker.
  const [shown, setShown] = useState(refund);
  const [session, setSession] = useState(0);
  const [wasOpen, setWasOpen] = useState(false);
  const open = refund !== null;
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setShown(refund);
      setSession((n) => n + 1);
    }
  }
  return (
    <Sheet open={open} onOpenChange={(next) => !next && onClose()}>
      <SheetContent
        side={isMobile ? "bottom" : "inline-end"}
        className={cn(
          "flex w-full flex-col overflow-hidden",
          isMobile ? "mx-1 h-[90vh] gap-0 rounded-t-4xl p-0" : "sm:max-w-xl",
        )}
      >
        {/* Remounted per refund, so a new one starts from its own links. */}
        {shown && <RefundLinkPicker key={session} {...props} refund={shown} />}
      </SheetContent>
    </Sheet>
  );
}

function RefundLinkPicker({
  refund,
  onClose,
  accountName,
  categories,
  appTimezone,
}: RefundLinkSheetProps & { refund: CashActivity }) {
  const { t } = useTranslation();
  const isMobile = useIsMobileViewport();
  const { formatDate } = useDateFormatting();
  const [search, setSearch] = useState("");
  const debouncedSearch = useDebouncedValue(search.trim(), 250);
  const candidatesQuery = useRefundLinkCandidates(refund.id, debouncedSearch);
  const linkMutation = useLinkRefund();
  /** Picked purchases, kept with their details while a search hides them. */
  const [picked, setPicked] = useState<Map<string, RefundLinkCandidate> | null>(null);

  const candidates = useMemo(() => candidatesQuery.data ?? [], [candidatesQuery.data]);
  // Until the user touches the selection, it is the refund's current link.
  const selection = useMemo(
    () => picked ?? new Map(candidates.filter((c) => c.linked).map((c) => [c.id, c])),
    [picked, candidates],
  );
  const refundAmount = Math.abs(Number(refund.amount ?? 0));
  const refundTexts = activityTexts(refund.description, refund.notes);
  const selectedTotal = [...selection.values()].reduce((sum, c) => sum + c.amount, 0);
  // Nothing to save until the user changes the refund's current purchases.
  const unchanged = picked === null;

  const toggle = (candidate: RefundLinkCandidate) => {
    const next = new Map(selection);
    if (next.has(candidate.id)) next.delete(candidate.id);
    else if (next.size < MAX_REFUND_PURCHASES) next.set(candidate.id, candidate);
    setPicked(next);
  };

  const save = () => {
    if (selection.size === 0) return;
    linkMutation.mutate(
      { refundId: refund.id, originalIds: [...selection.keys()] },
      { onSuccess: onClose },
    );
  };

  const dateOf = (value: string) =>
    formatDate(value, {
      day: "numeric",
      month: "short",
      year: "numeric",
      ...(appTimezone ? { timeZone: appTimezone } : {}),
    });

  // Picked purchases a search no longer shows stay listed above the results.
  const shownIds = new Set(candidates.map((c) => c.id));
  const pickedHidden = [...selection.values()].filter((c) => !shownIds.has(c.id));

  const renderCandidate = (candidate: RefundLinkCandidate) => {
    const checked = selection.has(candidate.id);
    const category = candidate.categoryId ? categories.get(candidate.categoryId) : undefined;
    const account = accountName(candidate.accountId);
    return (
      <li key={candidate.id}>
        <label
          className={cn(
            "hover:bg-muted/50 flex cursor-pointer items-start gap-3 rounded-md px-2 py-2 transition-colors",
            checked && "bg-muted/60",
          )}
        >
          <Checkbox
            className="mt-0.5"
            checked={checked}
            disabled={!checked && selection.size >= MAX_REFUND_PURCHASES}
            onCheckedChange={() => toggle(candidate)}
          />
          <div className="min-w-0 flex-1 space-y-0.5">
            <p className="truncate text-sm">{candidate.label?.trim() || "—"}</p>
            <p className="text-muted-foreground flex min-w-0 items-center gap-1.5 text-xs">
              <span className="shrink-0">{dateOf(candidate.activityDate)}</span>
              {account && (
                <>
                  <span aria-hidden="true">·</span>
                  <span className="truncate">{account}</span>
                </>
              )}
              {category ? (
                <>
                  <span aria-hidden="true">·</span>
                  <CategoryIconTile
                    icon={category.icon ?? null}
                    color={category.color ?? null}
                    className="h-4 w-4 shrink-0"
                    iconClassName="h-2.5 w-2.5"
                  />
                  <span className="truncate">
                    {getCategoryLabel(t, category.taxonomyId, category.id, category.name)}
                  </span>
                </>
              ) : candidate.splitCount > 0 ? (
                <>
                  <span aria-hidden="true">·</span>
                  <span className="shrink-0">
                    {t("spending:transactions.splitLines", { count: candidate.splitCount })}
                  </span>
                </>
              ) : null}
            </p>
            {candidate.refundedElsewhere > 0 && (
              <p className="text-muted-foreground text-xs">
                {t("spending:refundLinks.alreadyRefunded")}{" "}
                <PrivacyAmount value={candidate.refundedElsewhere} currency={candidate.currency} />
              </p>
            )}
          </div>
          <span className="text-destructive shrink-0 text-sm font-medium tabular-nums">
            -<PrivacyAmount value={candidate.amount} currency={candidate.currency} />
          </span>
        </label>
      </li>
    );
  };

  return (
    <>
      <SheetHeader className={cn(isMobile && "border-border border-b px-6 py-4 text-start")}>
        <SheetTitle>{t("spending:refundLinks.sheetTitle")}</SheetTitle>
        <SheetDescription>{t("spending:refundLinks.sheetDescription")}</SheetDescription>
      </SheetHeader>

      <div className={cn("flex min-h-0 flex-1 flex-col gap-3", isMobile ? "px-4 pt-4" : "px-1")}>
        <div className="bg-muted/40 flex items-center gap-3 rounded-lg border px-3 py-2.5">
          <span className="bg-success/10 text-success flex size-8 shrink-0 items-center justify-center rounded-full">
            <Icons.Undo className="size-4" aria-hidden="true" />
          </span>
          <div className="min-w-0 flex-1">
            <p className="truncate text-sm font-medium">
              {refundTexts.description ?? refundTexts.note ?? "—"}
            </p>
            <p className="text-muted-foreground truncate text-xs">
              {dateOf(refund.activityDate)}
              {accountName(refund.accountId) ? ` · ${accountName(refund.accountId)}` : ""}
            </p>
          </div>
          <span className="text-success shrink-0 text-sm font-semibold tabular-nums">
            +<PrivacyAmount value={refundAmount} currency={refund.currency} />
          </span>
        </div>

        <div className="relative">
          <Icons.Search
            className="text-muted-foreground pointer-events-none absolute start-2.5 top-1/2 size-4 -translate-y-1/2"
            aria-hidden="true"
          />
          <Input
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder={t("spending:refundLinks.searchPlaceholder")}
            aria-label={t("spending:refundLinks.searchPlaceholder")}
            className="ps-8"
          />
        </div>

        <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain">
          {candidatesQuery.isLoading ? (
            <div className="space-y-2 p-1">
              <Skeleton className="h-12" />
              <Skeleton className="h-12" />
              <Skeleton className="h-12" />
            </div>
          ) : candidatesQuery.isError ? (
            <p className="text-destructive p-3 text-sm">{t("spending:refundLinks.loadFailed")}</p>
          ) : candidates.length === 0 && pickedHidden.length === 0 ? (
            <div className="text-muted-foreground flex flex-col items-center gap-2 px-4 py-10 text-center text-sm">
              <Icons.Search className="size-5" aria-hidden="true" />
              {debouncedSearch
                ? t("spending:refundLinks.noMatch")
                : t("spending:refundLinks.noCandidates")}
            </div>
          ) : (
            <ul className="space-y-0.5 pb-2">
              {pickedHidden.map(renderCandidate)}
              {candidates.map(renderCandidate)}
            </ul>
          )}
        </div>
      </div>

      <SheetFooter
        className={cn(
          "border-t sm:flex-col sm:items-stretch",
          isMobile ? "border-border gap-3 px-4 py-4" : "gap-3 pt-4",
        )}
      >
        <div className="flex items-baseline justify-between gap-3 text-sm">
          <span className="text-muted-foreground">
            {t("spending:refundLinks.selectedCount", { count: selection.size })}
          </span>
          {selection.size > 0 && (
            <span className="tabular-nums">
              <PrivacyAmount value={selectedTotal} currency={refund.currency} />
            </span>
          )}
        </div>
        {selection.size > 0 && refundAmount > selectedTotal + 0.005 && (
          <p className="text-muted-foreground text-xs">{t("spending:refundLinks.exceeds")}</p>
        )}
        <div className="flex justify-end gap-2">
          <Button
            type="button"
            variant="outline"
            onClick={onClose}
            disabled={linkMutation.isPending}
            className={cn(isMobile && "flex-1")}
          >
            {t("common:cancel")}
          </Button>
          <Button
            type="button"
            onClick={save}
            disabled={selection.size === 0 || unchanged || linkMutation.isPending}
            className={cn(isMobile && "flex-1")}
          >
            {linkMutation.isPending ? (
              <Spinner className="me-2 size-4" />
            ) : (
              <Icons.Link className="me-2 size-4" aria-hidden="true" />
            )}
            {t("spending:refundLinks.confirm", { count: selection.size })}
          </Button>
        </div>
      </SheetFooter>
    </>
  );
}
