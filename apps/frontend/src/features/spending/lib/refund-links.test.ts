import { describe, expect, it } from "vitest";

import type { RefundLink } from "../types/refund-link";
import {
  attachRefundLinks,
  buildRefundLinkIndex,
  canLinkRefund,
  EMPTY_REFUND_LINK_INDEX,
  hideLinkedRefunds,
  netAfterRefundsTone,
  netOfRefunds,
  rowRefundLink,
  type RowRefundLink,
} from "./refund-links";

const line = (id: string, amount: number, date = "2026-03-01T10:00:00Z") => ({
  id,
  accountId: "card",
  activityDate: date,
  notes: id,
  amount,
  currency: "EUR",
});

// One refund of 56 for an 80 purchase; another of 30 split over two purchases.
const links: RefundLink[] = [
  { refund: line("refund-a", 56), originals: [{ ...line("purchase-a", 80), refunded: 56 }] },
  {
    refund: line("refund-b", 30),
    originals: [
      { ...line("purchase-b", 60), refunded: 20 },
      { ...line("purchase-c", 30), refunded: 10 },
    ],
  },
];

describe("buildRefundLinkIndex", () => {
  it("shows a purchase what was paid, refunded and left to pay", () => {
    const index = buildRefundLinkIndex(links);
    const purchase = index.byPurchase.get("purchase-a")!;
    expect(purchase.paid).toBe(80);
    expect(purchase.refunded).toBe(56);
    expect(purchase.net).toBe(24);
    expect(purchase.refunds.map((r) => r.line.id)).toEqual(["refund-a"]);
  });

  it("adds up several refunds of one purchase in cents", () => {
    const index = buildRefundLinkIndex([
      { refund: line("r1", 0.1), originals: [{ ...line("p", 1), refunded: 0.1 }] },
      { refund: line("r2", 0.2), originals: [{ ...line("p", 1), refunded: 0.2 }] },
    ]);
    const purchase = index.byPurchase.get("p")!;
    expect(purchase.refunded).toBe(0.3);
    expect(purchase.net).toBe(0.7);
    expect(purchase.refunds).toHaveLength(2);
  });

  it("tells a linked refund from a purchase and from an unlinked line", () => {
    const index = buildRefundLinkIndex(links);
    expect(rowRefundLink(index, "refund-b")).toMatchObject({ kind: "refund" });
    expect(rowRefundLink(index, "purchase-c")).toMatchObject({ kind: "purchase", net: 20 });
    expect(rowRefundLink(index, "other")).toBeNull();
    expect(buildRefundLinkIndex([])).toBe(EMPTY_REFUND_LINK_INDEX);
  });
});

describe("netOfRefunds", () => {
  const purchase = buildRefundLinkIndex(links).byPurchase.get("purchase-a")!;

  it("leaves what the refunds did not pay back, keeping the sign", () => {
    expect(netOfRefunds(-80, purchase)).toBe(-24);
    expect(netOfRefunds(80, purchase)).toBe(24);
  });

  it("cuts the refund in proportion when only part of the purchase is shown", () => {
    // A category filter keeps 20 of the 80: the refund is 70 % of it.
    expect(netOfRefunds(-20, purchase)).toBe(-6);
  });

  it("leaves other rows alone", () => {
    expect(netOfRefunds(-15, undefined)).toBe(-15);
  });
});

describe("hideLinkedRefunds", () => {
  const index = buildRefundLinkIndex(links);
  const rows = [
    { id: "purchase-a", netAmount: -80, netAmountBase: -88 },
    { id: "refund-a", netAmount: 56, netAmountBase: 61.6 },
    { id: "other", netAmount: -5 },
  ];

  it("keeps every row while the filter shows refunds", () => {
    expect(hideLinkedRefunds(rows, index, false)).toBe(rows);
  });

  it("drops linked refunds and nets their purchases, so the total is unchanged", () => {
    const shown = hideLinkedRefunds(rows, index, true);
    expect(shown.map((r) => r.id)).toEqual(["purchase-a", "other"]);
    expect(shown[0].netAmount).toBe(-24);
    expect(shown[0].netAmountBase).toBeCloseTo(-26.4);
    const total = (list: { netAmount: number }[]) => list.reduce((s, r) => s + r.netAmount, 0);
    expect(total(shown)).toBeCloseTo(total(rows));
  });
});

describe("attachRefundLinks", () => {
  const index = buildRefundLinkIndex(links);
  const vm = (
    id: string,
    netAmount: number,
  ): {
    activity: { id: string; netAmount: number };
    refundLink?: RowRefundLink | null;
    amountAfterRefunds?: number | null;
  } => ({ activity: { id, netAmount } });

  it("marks both sides of a link while refunds are shown", () => {
    const rows = attachRefundLinks([vm("purchase-a", -80), vm("refund-a", 56)], index, false);
    expect(rows.map((r) => r.refundLink?.kind)).toEqual(["purchase", "refund"]);
    expect(rows[0].amountAfterRefunds).toBeUndefined();
    expect(rows[0].activity.netAmount).toBe(-80);
  });

  it("shows each purchase net of its hidden refunds", () => {
    const rows = attachRefundLinks(
      [vm("purchase-b", -60), vm("refund-b", 30), vm("purchase-c", -30)],
      index,
      true,
    );
    expect(rows.map((r) => r.activity.id)).toEqual(["purchase-b", "purchase-c"]);
    expect(rows.map((r) => r.amountAfterRefunds)).toEqual([40, 20]);
    expect(rows.map((r) => r.activity.netAmount)).toEqual([-40, -20]);
  });
});

describe("canLinkRefund", () => {
  it("offers the link on money back in the spending bucket only", () => {
    expect(canLinkRefund({ cashFlowBucket: "spending", netAmount: 12 })).toBe(true);
    expect(canLinkRefund({ cashFlowBucket: "spending", netAmount: -12 })).toBe(false);
    expect(canLinkRefund({ cashFlowBucket: "income", netAmount: 12 })).toBe(false);
  });
});

describe("netAfterRefundsTone", () => {
  it("reads a purchase left to pay as an outflow", () => {
    expect(netAfterRefundsTone(24)).toBe("outflow");
  });
  it("reads a fully refunded purchase as settled, even with a rounding crumb", () => {
    expect(netAfterRefundsTone(0)).toBe("settled");
    expect(netAfterRefundsTone(0.004)).toBe("settled");
  });
  it("reads an over-refunded purchase as money in", () => {
    expect(netAfterRefundsTone(-5)).toBe("inflow");
  });
});
