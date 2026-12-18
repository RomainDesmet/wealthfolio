import { render, screen } from "@/test/render";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";

import type { Account } from "@/lib/types";
import { toRowVM } from "../lib/transactions-helpers";
import type { CashActivity } from "../types/cash-activity";
import { TransactionRowActions } from "./transaction-row-actions";

// The menu opens on pointer gestures jsdom does not produce; render its items
// in place so the test reads what it offers.
vi.mock("@wealthfolio/ui", async (importOriginal) => {
  const Passthrough = ({ children }: { children?: ReactNode }) => <div>{children}</div>;
  return {
    ...(await importOriginal<typeof import("@wealthfolio/ui")>()),
    DropdownMenu: Passthrough,
    DropdownMenuContent: Passthrough,
    DropdownMenuTrigger: Passthrough,
    DropdownMenuItem: ({ children, onClick }: { children?: ReactNode; onClick?: () => void }) => (
      <button type="button" onClick={onClick}>
        {children}
      </button>
    ),
  };
});

const account = { id: "cash", name: "Checking", accountType: "CASH" } as Account;

function menuFor(overrides: Partial<CashActivity>) {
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
}

describe("TransactionRowActions refund links", () => {
  it("offers Unlink on an activity that still names purchases, refund or not", () => {
    // A linked refund edited into a bonus: no link to show, `refund_of` kept.
    menuFor({ metadata: { refund_of: ["purchase"] } });

    expect(screen.getByRole("button", { name: "Unlink" })).toBeInTheDocument();
  });

  it("offers no Unlink on an activity that names no purchase", () => {
    menuFor({});

    expect(screen.queryByRole("button", { name: "Unlink" })).not.toBeInTheDocument();
  });
});
