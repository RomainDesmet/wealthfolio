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

export function buildRefundLinkIndex(links: RefundLink[]): RefundLinkIndex {
  if (links.length === 0) return EMPTY_REFUND_LINK_INDEX;
  const byRefund = new Map<string, RefundLink>();
  const byPurchase = new Map<string, PurchaseRefunds>();
  for (const link of links) {
    byRefund.set(link.refund.id, link);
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

type NetRow = { netAmount: number; netAmountBase?: number | null };

/** `row` with its nets reduced by what `purchase`'s refunds paid back. */
function reducedByRefunds<T extends NetRow>(row: T, purchase: PurchaseRefunds): T {
  const netAmount = netOfRefunds(row.netAmount, purchase);
  const ratio = row.netAmount === 0 ? 1 : netAmount / row.netAmount;
  return {
    ...row,
    netAmount,
    ...(typeof row.netAmountBase === "number" ? { netAmountBase: row.netAmountBase * ratio } : {}),
  };
}

/**
 * Activities as a list shows them when linked refunds are hidden: the refunds
 * left out, and each purchase's `netAmount` (and its base-currency twin)
 * reduced by what they paid back, so day totals still add up to the period's.
 */
export function hideLinkedRefunds<T extends NetRow & { id: string }>(
  rows: T[],
  index: RefundLinkIndex,
  hide: boolean,
): T[] {
  if (!hide || index.byRefund.size === 0) return rows;
  const out: T[] = [];
  for (const row of rows) {
    if (index.byRefund.has(row.id)) continue;
    const purchase = index.byPurchase.get(row.id);
    out.push(purchase ? reducedByRefunds(row, purchase) : row);
  }
  return out;
}

/**
 * Transaction rows with their refund links attached; with `hide`, linked
 * refunds leave and each purchase shows what was left to pay.
 */
export function attachRefundLinks<
  R extends {
    activity: NetRow & { id: string };
    refundLink?: RowRefundLink | null;
    amountAfterRefunds?: number | null;
  },
>(rows: R[], index: RefundLinkIndex, hide: boolean): R[] {
  if (index.byRefund.size === 0) return rows;
  const out: R[] = [];
  for (const row of rows) {
    const link = rowRefundLink(index, row.activity.id);
    if (!link) {
      out.push(row);
    } else if (link.kind === "refund") {
      if (!hide) out.push({ ...row, refundLink: link });
    } else if (hide) {
      out.push({
        ...row,
        refundLink: link,
        amountAfterRefunds: link.net,
        activity: reducedByRefunds(row.activity, link),
      });
    } else {
      out.push({ ...row, refundLink: link });
    }
  }
  return out;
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
