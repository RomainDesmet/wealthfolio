import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import type { Account } from "@/lib/types";
import { render, screen } from "@/test/render";
import { toRowVM, type TransactionRowVM } from "../lib/transactions-helpers";
import type { CashActivity } from "../types/cash-activity";
import { TransactionRowActions } from "./transaction-row-actions";

// The recurring item reads saved recurring payments; these tests are about the other items.
vi.mock("./make-recurring", async (importOriginal) => ({
  ...(await importOriginal<typeof import("./make-recurring")>()),
  RecurringMenuItem: () => null,
}));

function renderMenu(accountType: string) {
  const row = {
    activity: {
      id: "credit-1",
      accountId: "acct",
      activityType: "CREDIT",
      amount: "450",
      currency: "CAD",
    },
    category: null,
    splitCount: 0,
    needsReview: false,
  } as unknown as TransactionRowVM;
  const handler = vi.fn();
  render(
    <TransactionRowActions
      row={row}
      account={{ id: "acct", accountType, currency: "CAD" } as Account}
      onMarkReimbursement={handler}
      onEditSplits={handler}
      onEdit={handler}
      onDuplicate={handler}
      onDelete={handler}
      onLinkTransfer={handler}
    />,
  );
}

describe("TransactionRowActions", () => {
  // A payment saved as a card's refund/credit becomes the card's payment (#2740).
  it.each([
    ["CREDIT_CARD", true],
    ["CASH", false],
  ])("offers a %s account's credit Make it a transfer: %s", async (accountType, offered) => {
    const user = userEvent.setup();
    renderMenu(accountType);
    await user.click(screen.getByRole("button", { name: /actions/i }));
    await screen.findByRole("menuitem", { name: /edit/i });

    expect(!!screen.queryByRole("menuitem", { name: /Make it a transfer/ })).toBe(offered);
  });
});

const account = { id: "cash", name: "Checking", accountType: "CASH" } as Account;

async function openMenuFor(overrides: Partial<CashActivity>) {
  const activity = {
    id: "row",
    activityType: "CREDIT",
    subtype: "BONUS",
    activityDate: "2026-12-05T12:00:00.000Z",
    accountId: "cash",
    amount: "56",
    currency: "EUR",
    cashFlowBucket: "income",
    assignments: [],
    splits: [],
    isUserModified: false,
    needsReview: false,
    netAmount: 56,
    status: "POSTED",
    ...overrides,
  } as unknown as CashActivity;
  const user = userEvent.setup();
  render(
    <TransactionRowActions
      row={toRowVM(activity, new Map())}
      account={account}
      onMarkReimbursement={vi.fn()}
      onEditSplits={vi.fn()}
      onEdit={vi.fn()}
      onDuplicate={vi.fn()}
      onDelete={vi.fn()}
      onLinkRefund={vi.fn()}
      onUnlinkRefund={vi.fn()}
    />,
  );
  await user.click(screen.getByRole("button", { name: /actions/i }));
  await screen.findByRole("menuitem", { name: /edit/i });
}

describe("TransactionRowActions refund links", () => {
  it("offers Unlink on an activity that still names purchases, refund or not", async () => {
    // A linked refund edited into a bonus: no link to show, `refund_of` kept.
    await openMenuFor({ metadata: { refund_of: ["purchase"] } });

    expect(screen.getByRole("menuitem", { name: "Unlink" })).toBeInTheDocument();
  });

  it("offers no Unlink on an activity that names no purchase", async () => {
    await openMenuFor({});

    expect(screen.queryByRole("menuitem", { name: "Unlink" })).not.toBeInTheDocument();
  });
});
