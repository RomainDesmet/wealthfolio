import type { HiddenRefunds } from "../types/cash-activity";
import type { RefundLink, RefundLinkLine, RefundLinkOriginal } from "../types/refund-link";

/** A purchase's side of its links: what was paid, refunded, and is left. */
export interface PurchaseRefunds {
  purchase: RefundLinkLine;
  refunds: { line: RefundLinkLine; refunded: number }[];
  paid: number;
  refunded: number;
  /** Paid less refunded — what stayed the user's to pay; negative when over-refunded. */
  net: number;
}

/** How one row takes part in refund links, as its chip shows it. */
export type RowRefundLink =
  | { kind: "refund"; refund: RefundLinkLine; originals: RefundLinkOriginal[] }
  | ({ kind: "purchase" } & PurchaseRefunds);

export interface RefundLinkIndex {
  byRefund: Map<string, RefundLink>;
  byPurchase: Map<string, PurchaseRefunds>;
}

export const EMPTY_REFUND_LINK_INDEX: RefundLinkIndex = {
  byRefund: new Map(),
  byPurchase: new Map(),
};

/** Cents, so sums of refund parts do not drift. */
const cents = (value: number) => Math.round(value * 100) / 100;

/** Adds `link`'s part of each of its purchases to their side of the links. */
function addToPurchases(byPurchase: Map<string, PurchaseRefunds>, link: RefundLink) {
  for (const original of link.originals) {
    const { refunded, ...purchase } = original;
    const entry = byPurchase.get(original.id) ?? {
      purchase,
      refunds: [],
      paid: purchase.amount,
      refunded: 0,
      net: purchase.amount,
    };
    entry.refunds.push({ line: link.refund, refunded });
    entry.refunded = cents(entry.refunded + refunded);
    entry.net = cents(entry.paid - entry.refunded);
    byPurchase.set(original.id, entry);
  }
}

export function buildRefundLinkIndex(links: RefundLink[]): RefundLinkIndex {
  if (links.length === 0) return EMPTY_REFUND_LINK_INDEX;
  const byRefund = new Map<string, RefundLink>();
  const byPurchase = new Map<string, PurchaseRefunds>();
  for (const link of links) {
    byRefund.set(link.refund.id, link);
    addToPurchases(byPurchase, link);
  }
  return { byRefund, byPurchase };
}

/** The row's link, if it is a linked refund or a purchase with refunds. */
export function rowRefundLink(index: RefundLinkIndex, activityId: string): RowRefundLink | null {
  const link = index.byRefund.get(activityId);
  if (link) return { kind: "refund", refund: link.refund, originals: link.originals };
  const purchase = index.byPurchase.get(activityId);
  return purchase ? { kind: "purchase", ...purchase } : null;
}

export function isLinkedRefund(index: RefundLinkIndex, activityId: string): boolean {
  return index.byRefund.has(activityId);
}

/**
 * What a purchase's row shows once its linked refunds are hidden: the part of
 * `signed` (a signed amount of the purchase, all of it or only the share a
 * category filter keeps) left after them. The refunds are cut in the same
 * proportion, as the inherited split lines do, so a partial view nets right.
 */
export function netOfRefunds(signed: number, purchase: PurchaseRefunds | undefined): number {
  if (!purchase || purchase.paid === 0 || signed === 0) return signed;
  const share = Math.abs(signed) / purchase.paid;
  const left = Math.abs(signed) - purchase.refunded * share;
  return cents(Math.sign(signed) * left);
}

/**
 * The linked refunds a list of rows can fold into their purchases: those whose
 * every purchase is among `ids` too, the list's own rows. A refund whose
 * purchase is outside the list (another period, account or category) stays,
 * and its purchase stays whole. For each purchase, its side of the refunds it
 * takes in, so `netOfRefunds` takes off just those; the rows keep adding up.
 * Mirrors the server's fold of a search result.
 */
export function refundsFoldedWithin(
  index: RefundLinkIndex,
  ids: ReadonlySet<string>,
): { refunds: Set<string>; byPurchase: Map<string, PurchaseRefunds> } {
  const refunds = new Set<string>();
  const byPurchase = new Map<string, PurchaseRefunds>();
  for (const link of index.byRefund.values()) {
    if (!ids.has(link.refund.id) || !link.originals.every((o) => ids.has(o.id))) continue;
    refunds.add(link.refund.id);
    addToPurchases(byPurchase, link);
  }
  return { refunds, byPurchase };
}

type NetRow = {
  id: string;
  netAmount: number;
  netAmountBase?: number | null;
  hiddenRefunds?: HiddenRefunds | null;
};

/**
 * Transaction rows with their refund links attached. A purchase the search
 * folded hidden refunds into (`hiddenRefunds`, set by the server only when
 * the refunds and all their purchases are in the result) shows what was left
 * to pay: its nets take the refunds' part back, so day totals still add up
 * to the search's net.
 */
export function attachRefundLinks<
  R extends {
    activity: NetRow;
    refundLink?: RowRefundLink | null;
    amountAfterRefunds?: number | null;
  },
>(rows: R[], index: RefundLinkIndex): R[] {
  if (index.byRefund.size === 0 && !rows.some((row) => row.activity.hiddenRefunds)) return rows;
  return rows.map((row) => {
    const link = rowRefundLink(index, row.activity.id);
    const hidden = row.activity.hiddenRefunds;
    if (!hidden) return link ? { ...row, refundLink: link } : row;
    const netAmount = cents(row.activity.netAmount + hidden.netAmount);
    const base = row.activity.netAmountBase;
    return {
      ...row,
      refundLink: link,
      // Positive while something is left to pay, negative once over-refunded.
      amountAfterRefunds: -netAmount,
      activity: {
        ...row.activity,
        netAmount,
        ...(typeof base === "number"
          ? {
              netAmountBase:
                typeof hidden.netAmountBase === "number" ? base + hidden.netAmountBase : null,
            }
          : {}),
      },
    };
  });
}

/** Whether the activity names purchases it pays back, linked or not any more. */
export function hasRefundOf(activity: { metadata?: Record<string, unknown> | null }): boolean {
  const ids = activity.metadata?.refund_of;
  return Array.isArray(ids) && ids.some((id) => typeof id === "string" && id.trim() !== "");
}

/**
 * Whether an activity can be linked to its purchases: a refund, i.e. a credit
 * that reduces spending (money in, in the spending bucket).
 */
export function canLinkRefund(activity: { cashFlowBucket?: string; netAmount?: number }): boolean {
  return activity.cashFlowBucket === "spending" && (activity.netAmount ?? 0) > 0;
}

/**
 * How a purchase shown net of its refunds reads: nothing left is neutral, an
 * over-refunded purchase reads as money in.
 */
export function netAfterRefundsTone(net: number): "outflow" | "settled" | "inflow" {
  if (Math.abs(net) < 0.005) return "settled";
  return net > 0 ? "outflow" : "inflow";
}
