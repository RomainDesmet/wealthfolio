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
  threshold: null as number | null,
  // "elsewhere": left out on an account this report does not show.
  dismissed: ["gym", "elsewhere"] as string[],
  saveSettings: vi.fn(),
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
    accounts: [
      {
        id: "checking",
        name: "Checking",
        accountType: "CASH",
        currency: "EUR",
        level: "immediate",
        levelIsSet: false,
        balances: [-50, 2100],
        closingBalance: 2100,
      },
      {
        id: "savings",
        name: "Passbook",
        accountType: "CASH",
        currency: "EUR",
        level: "savings",
        levelIsSet: false,
        balances: [1050, 73],
        closingBalance: 73,
      },
    ],
    reserve: {
      monthsCovered: 7.4,
      cash: 2173,
      averageMonthlySpending: 293.65,
      averageFrom: "2024-08",
      averageTo: "2025-07",
      history: [],
    },
    transfers: [
      {
        month: "2025-06",
        fromAccountId: "checking",
        toAccountId: "savings",
        amount: 500,
        count: 2,
      },
    ],
    transferAccounts: [
      { id: "checking", name: "Checking", accountType: "CASH", level: "immediate", retained: true },
      { id: "savings", name: "Passbook", accountType: "CASH", level: "savings", retained: true },
    ],
    charges: [
      {
        year: 2025,
        accountId: "savings",
        interest: 3,
        effectiveRate: 0.03,
        fees: 0,
        taxes: 0.9,
        partial: false,
      },
    ],
    forecast: {
      startDate: "2025-08-01",
      dates: forecastDates,
      everyday: {
        accountIds: ["checking"],
        expected: forecastDates.map((_, i) => 2100 - 60 * i),
        low: forecastDates.map((_, i) => 2100 - 60 * i - i),
        high: forecastDates.map((_, i) => 2100 - 60 * i + i),
        ranged: true,
        possiblyBelowZero: forecastDates[34],
      },
      accounts: [
        {
          accountId: "checking",
          expected: forecastDates.map((_, i) => 2100 - 60 * i),
          firstBelowZero: forecastDates[35],
        },
        {
          accountId: "savings",
          expected: forecastDates.map(() => 73),
          firstBelowZero: null,
        },
      ],
      recurrences: [
        {
          id: "rent",
          accountId: "checking",
          label: "Rent",
          cadence: "monthly",
          amount: -800,
        },
        {
          id: "gym",
          accountId: "checking",
          label: "Gym",
          cadence: "weekly",
          amount: -12,
        },
      ],
      operations: [
        {
          date: "2025-08-05",
          recurrenceId: "rent",
          accountId: "checking",
          label: "Rent",
          amount: -800,
        },
        {
          date: "2025-10-05",
          recurrenceId: "rent",
          accountId: "checking",
          label: "Rent",
          amount: -800,
        },
      ],
    },
  };
}

/** 91 days from 1 August 2025. */
const forecastDates = Array.from({ length: 91 }, (_, i) =>
  new Date(Date.UTC(2025, 7, 1 + i)).toISOString().slice(0, 10),
);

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
vi.mock("../hooks/use-treasury-settings", () => ({
  useTreasurySettings: () => ({
    settings: {
      liquidityLevels: {},
      lowBalanceThreshold: mocks.threshold,
      dismissedRecurrences: mocks.dismissed,
    },
  }),
  useUpdateTreasurySettings: () => ({ mutate: mocks.saveSettings }),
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
  mocks.threshold = null;
  mocks.dismissed = ["gym", "elsewhere"];
  mocks.saveSettings = vi.fn();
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

  it("says how many months of spending the cash covers, and over which months", () => {
    setup();
    const reserve = screen.getByTestId("treasury-reserve");
    expect(reserve).toHaveTextContent("7.4 months of spending covered");
    expect(reserve).toHaveTextContent("€2,173.00");
    expect(reserve).toHaveTextContent("€293.65");
    expect(reserve).toHaveTextContent("from August 2024 to July 2025");
  });

  it("splits the cash by how readily it can be spent, each account's level deduced", () => {
    setup();
    expect(screen.getByTestId("treasury-level-immediate")).toHaveTextContent("€2,100.00");
    expect(screen.getByTestId("treasury-level-savings")).toHaveTextContent("€73.00");
    expect(screen.queryByTestId("treasury-level-locked")).toBeNull();
    expect(screen.getByRole("combobox", { name: "Level of Passbook" })).toHaveTextContent(
      /Accessible savings\s*· auto/,
    );
  });

  it("counts the everyday days below zero and below the threshold", () => {
    mocks.threshold = 500;
    setup();
    expect(screen.getByTestId("treasury-days-below-zero")).toHaveTextContent("1 day");
    expect(screen.getByTestId("treasury-days-below-threshold")).toHaveTextContent("1 day");
  });

  it("saves the threshold, and clears it when emptied", () => {
    setup();
    const input = within(screen.getByTestId("treasury-low-points")).getByRole("textbox");
    fireEvent.focus(input);
    fireEvent.change(input, { target: { value: "300" } });
    fireEvent.blur(input);
    expect(mocks.saveSettings).toHaveBeenLastCalledWith({ lowBalanceThreshold: 300 });
  });

  it("lists the transfers between the user's own accounts", () => {
    setup();
    const transfers = screen.getByTestId("treasury-transfers");
    expect(transfers).toHaveTextContent("To accessible savings");
    expect(transfers).toHaveTextContent("Checking → Passbook");
    expect(transfers).toHaveTextContent("2 transfers");
  });

  it("shows the interest with its observed rate, and the taxes", () => {
    setup();
    const charges = screen.getByTestId("treasury-charges");
    expect(charges).toHaveTextContent("Passbook");
    expect(charges).toHaveTextContent("€3.00");
    expect(charges).toHaveTextContent("3.00%");
    expect(charges).toHaveTextContent("€0.90");
  });

  it("hides the new sections' amounts with the balances too", () => {
    localStorage.setItem("privacy-settings", "true");
    setup();
    for (const id of [
      "treasury-reserve",
      "treasury-liquidity",
      "treasury-transfers",
      "treasury-charges",
      "treasury-forecast",
    ]) {
      expect(screen.getByTestId(id)).not.toHaveTextContent("€");
    }
    expect(screen.getByTestId("treasury-charges")).not.toHaveTextContent("%");
  });

  it("projects the everyday money with its likely range and the expected operations", () => {
    setup();
    const forecast = screen.getByTestId("treasury-forecast");
    expect(screen.getByTestId("treasury-forecast-summary")).toHaveTextContent(
      /In 30 days, everyday money would be around €300\.00 — likely between €270\.00 and €330\.00/,
    );
    const operations = screen.getByTestId("treasury-forecast-operations");
    expect(within(operations).getAllByRole("listitem")).toHaveLength(1);
    expect(operations).toHaveTextContent("Rent");
    expect(operations).toHaveTextContent("every month");
    expect(operations).toHaveTextContent("−€800.00");
    expect(forecast).toHaveTextContent("An estimate, not a certainty");
    expect(forecast).toHaveTextContent(
      "Moves between your own accounts (to savings and back) are left out of that usual course",
    );

    fireEvent.click(screen.getByRole("button", { name: "90 d" }));
    expect(within(operations).getAllByRole("listitem")).toHaveLength(2);
  });

  it("names unlabelled interest, never by its type code, at its quarterly rhythm", () => {
    const report = fixture();
    report.forecast.recurrences.push({
      id: "interest",
      accountId: "savings",
      label: "",
      cadence: "quarterly",
      amount: 30,
    });
    report.forecast.operations.splice(1, 0, {
      date: "2025-08-10",
      recurrenceId: "interest",
      accountId: "savings",
      label: "",
      amount: 30,
    });
    mocks.report = report;
    setup();
    const operations = screen.getByTestId("treasury-forecast-operations");
    const interest = within(operations).getAllByRole("listitem")[1];
    expect(interest).toHaveTextContent("Interest");
    expect(interest).toHaveTextContent("every quarter");
    expect(
      screen.getByRole("button", { name: "Leave “Interest” out of the forecast" }),
    ).toBeInTheDocument();
  });

  it("dismisses a wrongly found recurring operation, and restores it", () => {
    setup();
    // Only the operation clicked: the server adds it to the others, those of the accounts
    // this report does not show included.
    fireEvent.click(screen.getByRole("button", { name: "Leave “Rent” out of the forecast" }));
    expect(mocks.saveSettings).toHaveBeenLastCalledWith({ dismissRecurrences: ["rent"] });

    fireEvent.click(screen.getByRole("button", { name: "1 operation left out" }));
    expect(screen.getByTestId("treasury-forecast-dismissed")).toHaveTextContent("Gym");
    fireEvent.click(screen.getByRole("button", { name: "Restore" }));
    expect(mocks.saveSettings).toHaveBeenLastCalledWith({ restoreRecurrences: ["gym"] });
  });

  it("hides a dismissed operation at once, before the report is computed again", () => {
    mocks.dismissed = ["gym", "rent"];
    setup();
    expect(screen.queryByTestId("treasury-forecast-operations")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "2 operations left out" })).toBeInTheDocument();
  });

  it("warns when an account is expected under zero, as a possibility", () => {
    setup();
    expect(screen.getByTestId("treasury-forecast-alerts")).toHaveTextContent(
      /Checking could go below zero around September 5 if the usual operations repeat/,
    );
  });

  it("points to the spending settings when no account is tracked", () => {
    mocks.trackedAccountIds = [];
    setup();
    expect(screen.getByText(/No account is tracked for spending yet/)).toBeInTheDocument();
    expect(screen.queryByTestId("treasury-months")).toBeNull();
  });
});
