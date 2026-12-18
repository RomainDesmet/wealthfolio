import { describe, expect, it } from "vitest";

import type { RefundLink } from "../types/refund-link";
import {
  attachRefundLinks,
  buildRefundLinkIndex,
  canLinkRefund,
  EMPTY_REFUND_LINK_INDEX,
  hasRefundOf,
  netAfterRefundsTone,
  netOfRefunds,
  refundsFoldedWithin,
  rowRefundLink,
  type RowRefundLink,
} from "./refund-links";
import type { HiddenRefunds } from "../types/cash-activity";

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

describe("refundsFoldedWithin", () => {
  const index = buildRefundLinkIndex(links);

  it("folds a refund whose purchases are all listed", () => {
    const folded = refundsFoldedWithin(index, new Set(["purchase-a", "refund-a", "other"]));
    expect([...folded.refunds]).toEqual(["refund-a"]);
    expect(folded.byPurchase.get("purchase-a")).toMatchObject({ refunded: 56, net: 24 });
  });

  it("keeps a refund whose purchase is outside the list, and its purchase whole", () => {
    // December alone: the November purchase is not listed.
    expect(refundsFoldedWithin(index, new Set(["refund-a"])).refunds.size).toBe(0);
    // November alone: the purchase is listed without its refund.
    const november = refundsFoldedWithin(index, new Set(["purchase-a"]));
    expect(november.byPurchase.size).toBe(0);
    // One of two purchases listed: nothing folds.
    const partial = refundsFoldedWithin(index, new Set(["refund-b", "purchase-b"]));
    expect(partial.refunds.size).toBe(0);
    expect(netOfRefunds(-60, partial.byPurchase.get("purchase-b"))).toBe(-60);
  });

  it("leaves rows adding up to the same total", () => {
    const rows = [
      { id: "purchase-b", net: -60 },
      { id: "refund-b", net: 30 },
      { id: "purchase-c", net: -30 },
    ];
    const folded = refundsFoldedWithin(index, new Set(rows.map((r) => r.id)));
    const shown = rows
      .filter((r) => !folded.refunds.has(r.id))
      .map((r) => netOfRefunds(r.net, folded.byPurchase.get(r.id)));
    expect(shown).toEqual([-40, -20]);
    expect(shown.reduce((a, b) => a + b, 0)).toBe(-60);
  });
});

describe("attachRefundLinks", () => {
  const index = buildRefundLinkIndex(links);
  const vm = (
    id: string,
    netAmount: number,
    hiddenRefunds?: HiddenRefunds,
    netAmountBase?: number,
  ): {
    activity: {
      id: string;
      netAmount: number;
      netAmountBase?: number;
      hiddenRefunds?: HiddenRefunds;
    };
    refundLink?: RowRefundLink | null;
    amountAfterRefunds?: number | null;
  } => ({ activity: { id, netAmount, hiddenRefunds, netAmountBase } });

  it("marks both sides of a link and leaves the amounts alone", () => {
    const rows = attachRefundLinks([vm("purchase-a", -80), vm("refund-a", 56)], index);
    expect(rows.map((r) => r.refundLink?.kind)).toEqual(["purchase", "refund"]);
    expect(rows[0].amountAfterRefunds).toBeUndefined();
    expect(rows[0].activity.netAmount).toBe(-80);
  });

  it("takes off a purchase only the refunds the search folded into it", () => {
    // purchase-a has one refund of 56 in all; the search folded 20 of it here.
    const rows = attachRefundLinks(
      [vm("purchase-a", -80, { refundIds: ["refund-a"], netAmount: 20, netAmountBase: 22 }, -88)],
      index,
    );
    expect(rows[0].amountAfterRefunds).toBe(60);
    expect(rows[0].activity.netAmount).toBe(-60);
    expect(rows[0].activity.netAmountBase).toBe(-66);
    expect(rows[0].refundLink).toMatchObject({ kind: "purchase", refunded: 56 });
  });

  it("shows an over-refunded purchase as money in", () => {
    const rows = attachRefundLinks(
      [vm("purchase-a", -30, { refundIds: ["refund-a"], netAmount: 40 })],
      index,
    );
    expect(rows[0].amountAfterRefunds).toBe(-10);
    expect(netAfterRefundsTone(rows[0].amountAfterRefunds!)).toBe("inflow");
  });
});

describe("hasRefundOf", () => {
  it("is set while the activity names purchases, linked or not", () => {
    expect(hasRefundOf({ metadata: { refund_of: ["p"] } })).toBe(true);
    expect(hasRefundOf({ metadata: { refund_of: [] } })).toBe(false);
    expect(hasRefundOf({ metadata: { refund_of: [" "] } })).toBe(false);
    expect(hasRefundOf({ metadata: null })).toBe(false);
    expect(hasRefundOf({})).toBe(false);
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
