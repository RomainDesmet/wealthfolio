import { render, screen } from "@/test/render";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { RecentActivityCard } from "./recent-activity-card";
import { buildRefundLinkIndex } from "../lib/refund-links";
import type { Activity } from "@/lib/types";

vi.mock("@tanstack/react-query", () => ({
  useQueries: vi.fn(() => []),
}));

function renderRecentActivityCard(activities: Activity[] = []) {
  return render(
    <MemoryRouter>
      <RecentActivityCard activities={activities} categoriesMeta={new Map()} />
    </MemoryRouter>,
  );
}

describe("RecentActivityCard", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("shows the standard empty state without a setup link", () => {
    renderRecentActivityCard();

    expect(screen.getByText("No recent activity.")).toBeInTheDocument();
    expect(screen.queryByText("No spending accounts selected.")).not.toBeInTheDocument();
    expect(
      screen.queryByRole("link", { name: "Open spending settings →" }),
    ).not.toBeInTheDocument();
  });

  it("labels each activity with its own currency, not the base currency", () => {
    const activity: Activity = {
      id: "1",
      accountId: "acc-1",
      activityDate: new Date().toISOString().slice(0, 10),
      activityType: "WITHDRAWAL",
      amount: "100",
      currency: "EUR",
      notes: "Coffee",
    } as unknown as Activity;

    renderRecentActivityCard([activity]);

    const row = screen.getByText("Coffee").closest("a");
    expect(row).toBeInTheDocument();
    expect(row?.textContent).toContain("€");
    expect(row?.textContent).not.toContain("$");
  });
  describe("with linked refunds hidden", () => {
    const today = new Date().toISOString().slice(0, 10);
    const row = (id: string, type: string, amount: string, subtype?: string) =>
      ({
        id,
        accountId: "cash",
        activityDate: today,
        activityType: type,
        subtype,
        amount,
        currency: "EUR",
        notes: id,
      }) as unknown as Activity;
    const line = (id: string, amount: number) => ({
      id,
      accountId: "cash",
      activityDate: today,
      notes: id,
      amount,
      currency: "EUR",
    });
    const refundLinks = buildRefundLinkIndex([
      { refund: line("Refund", 40), originals: [{ ...line("Purchase", 30), refunded: 40 }] },
    ]);
    const renderWith = (activities: Activity[]) =>
      render(
        <MemoryRouter>
          <RecentActivityCard
            activities={activities}
            accountTypeById={new Map([["cash", "CASH"]])}
            categoriesMeta={new Map()}
            refundLinks={refundLinks}
            hideLinkedRefunds
          />
        </MemoryRouter>,
      );

    it("folds a refund listed with its purchase, an over-refunded one reading as money in", () => {
      renderWith([row("Purchase", "WITHDRAWAL", "30"), row("Refund", "CREDIT", "40", "REFUND")]);

      expect(screen.queryByText("Refund")).not.toBeInTheDocument();
      const purchase = screen.getByText("Purchase").closest("a");
      expect(purchase?.textContent).toContain("+");
      expect(purchase?.textContent).toContain("10.00");
      expect(purchase?.textContent).not.toContain("−");
    });

    it("keeps a refund whose purchase is not among the rows", () => {
      renderWith([row("Refund", "CREDIT", "40", "REFUND")]);

      expect(screen.getByText("Refund")).toBeInTheDocument();
    });
  });
});
