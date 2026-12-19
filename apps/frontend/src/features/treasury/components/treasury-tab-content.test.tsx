import { fireEvent, render, screen, within } from "@/test/render";
import { MemoryRouter, useLocation } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { PrivacyProvider } from "@/context/privacy-context";

import type { TreasuryFlows, TreasuryReport, TreasuryRequest } from "../types";
import TreasuryTabContent from "./treasury-tab-content";

const mocks = vi.hoisted(() => ({
  requests: [] as unknown[],
  report: undefined as unknown,
  trackedAccountIds: ["checking", "savings"] as string[],
  viewFilter: { accountIds: null as string[] | null, categoryIds: null as string[] | null },
}));

const NONE: TreasuryFlows = {
  income: 0,
  spending: 0,
  excludedSpending: 0,
  saved: 0,
  fromSavings: 0,
  internalTransfers: 0,
  other: 0,
  pending: 0,
  unexplained: 0,
};

function fixture(): TreasuryReport {
  const june = {
    ...NONE,
    income: 2000,
    spending: 80,
    excludedSpending: 300,
    saved: 500,
    other: -2,
  };
  const july = { ...NONE, spending: 40, fromSavings: 50, other: 15, pending: 40, unexplained: -10 };
  return {
    baseCurrency: "EUR",
    accountIds: ["checking", "savings"],
    startDate: "2025-06-01",
    endDate: "2025-07-31",
    openingBalance: 1000,
    closingBalance: 2173,
    flows: {
      ...NONE,
      income: 2000,
      spending: 120,
      excludedSpending: 300,
      saved: 500,
      fromSavings: 50,
      other: 13,
      pending: 40,
      unexplained: -10,
    },
    months: [
      {
        month: "2025-06",
        startDate: "2025-06-01",
        endDate: "2025-06-30",
        openingBalance: 1000,
        closingBalance: 2118,
        flows: june,
      },
      {
        month: "2025-07",
        startDate: "2025-07-01",
        endDate: "2025-07-31",
        openingBalance: 2118,
        closingBalance: 2173,
        flows: july,
      },
    ],
    dailyBalances: [
      { date: "2025-06-01", balance: 1000 },
      { date: "2025-07-31", balance: 2173 },
    ],
  };
}

vi.mock("@/lib/settings-provider", () => ({
  useSettingsContext: () => ({ settings: { baseCurrency: "EUR", timezone: "Europe/Paris" } }),
}));
vi.mock("@/features/spending/hooks/use-spending-settings", () => ({
  useSpendingSettings: () => ({
    accountIds: mocks.trackedAccountIds,
    excludedCategoryIds: ["cat_travel"],
    isLoading: false,
  }),
}));
vi.mock("@/features/spending/hooks/use-spending-view-filter", () => ({
  useSpendingViewFilter: () => ({ filter: { ...mocks.viewFilter, hideLinkedRefunds: false } }),
  useActiveSpendingFilterCaption: () => (mocks.viewFilter.accountIds ? "Checking" : null),
}));
vi.mock("../hooks/use-treasury-report", () => ({
  useTreasuryReport: (request: TreasuryRequest) => {
    mocks.requests.push(request);
    return { data: mocks.report, isLoading: false, isError: false, refetch: vi.fn() };
  },
}));
vi.mock("@/pages/dashboard/balance", () => ({
  default: ({ targetValue }: { targetValue: number }) => (
    <span data-testid="closing-balance">{targetValue}</span>
  ),
}));
vi.mock("@/features/spending/components/cash-flow-strip", () => ({
  CashFlowStrip: ({ spending }: { spending: number }) => (
    <span data-testid="strip-spending">{spending}</span>
  ),
}));
vi.mock("@/features/spending/components/spending-period-toggle", () => ({
  SpendingPeriodSelector: () => null,
}));
vi.mock("./treasury-balance-chart", () => ({ TreasuryBalanceChart: () => null }));

function Location() {
  const location = useLocation();
  return (
    <output data-testid="location">
      {location.pathname}
      {location.search}
    </output>
  );
}

function setup() {
  return render(
    <MemoryRouter initialEntries={["/dashboard"]}>
      <PrivacyProvider>
        <TreasuryTabContent />
        <Location />
      </PrivacyProvider>
    </MemoryRouter>,
  );
}

beforeEach(() => {
  localStorage.clear();
  localStorage.setItem("dashboard-period", JSON.stringify({ kind: "year", year: 2025 }));
  mocks.requests = [];
  mocks.report = fixture();
  mocks.trackedAccountIds = ["checking", "savings"];
  mocks.viewFilter = { accountIds: null, categoryIds: null };
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-11-08T12:00:00Z"));
});
afterEach(() => {
  vi.useRealTimers();
  localStorage.clear();
});

describe("TreasuryTabContent", () => {
  it("asks for the dashboard's shared period in the app's time zone, and the view's accounts", () => {
    mocks.viewFilter = { accountIds: ["checking"], categoryIds: ["cat_food"] };
    setup();
    expect(mocks.requests.at(-1)).toEqual({
      startDate: "2024-12-31T23:00:00.000Z",
      endDate: "2025-12-31T22:59:59.999Z",
      accountIds: ["checking"],
    });
    expect(screen.getByTestId("dashboard-period-caption")).toHaveTextContent("Treasury · 2025");
    // The category filter can't narrow a balance: the tab says so.
    expect(screen.getByTestId("treasury-reconciliation").parentElement).toHaveTextContent(
      "category filter doesn't apply here",
    );
  });

  it("shows the closing balance and the Spending tab's own spending figure", () => {
    setup();
    expect(screen.getByTestId("closing-balance")).toHaveTextContent("2173");
    expect(screen.getByTestId("strip-spending")).toHaveTextContent("120");
  });

  it("walks from the opening to the closing balance, the difference flagged", () => {
    setup();
    const list = screen.getByTestId("treasury-reconciliation");
    expect(within(list).getByText("Balance on May 31, 2025")).toBeInTheDocument();
    expect(within(list).getByText("Balance on Jul 31, 2025")).toBeInTheDocument();
    expect(within(list).getByTestId("treasury-line-spending")).toHaveTextContent("−€120.00");
    expect(within(list).getByTestId("treasury-line-excludedSpending")).toHaveTextContent(
      "−€300.00",
    );
    expect(within(list).getByTestId("treasury-line-unexplained")).toHaveTextContent("−€10.00");
    expect(within(list).queryByTestId("treasury-line-internalTransfers")).toBeNull();
    expect(screen.getByTestId("treasury-unexplained-notice")).toBeInTheDocument();
  });

  it("opens a line's activities in the transactions view, with the period and its types", () => {
    setup();
    fireEvent.click(screen.getByTestId("treasury-line-saved"));
    expect(screen.getByTestId("location")).toHaveTextContent(
      "/activities?tab=spending&from=2025-06-01&to=2025-07-31&types=TRANSFER_OUT",
    );
  });

  it("lists the excluded spending by its categories", () => {
    setup();
    fireEvent.click(screen.getByTestId("treasury-line-excludedSpending"));
    expect(screen.getByTestId("location")).toHaveTextContent(
      "/activities?tab=spending&category=cat_travel&from=2025-06-01&to=2025-07-31",
    );
  });

  it("lists the months newest first and opens one into its own reconciliation", () => {
    setup();
    const rows = screen.getAllByTestId("treasury-month-row");
    expect(rows.map((row) => row.textContent)).toEqual([
      expect.stringContaining("July"),
      expect.stringContaining("June"),
    ]);
    fireEvent.click(within(rows[1]).getByRole("button", { name: "June" }));
    expect(screen.getAllByTestId("treasury-reconciliation")).toHaveLength(2);
    fireEvent.click(screen.getByText("See this month's activities"));
    expect(screen.getByTestId("location")).toHaveTextContent(
      "/activities?tab=spending&from=2025-06-01&to=2025-06-30",
    );
  });

  it("hides the amounts with the balances", () => {
    localStorage.setItem("privacy-settings", "true");
    setup();
    expect(screen.getByTestId("treasury-line-spending")).not.toHaveTextContent("€");
  });

  it("points to the spending settings when no account is tracked", () => {
    mocks.trackedAccountIds = [];
    setup();
    expect(screen.getByText(/No account is tracked for spending yet/)).toBeInTheDocument();
    expect(screen.queryByTestId("treasury-months")).toBeNull();
  });
});
