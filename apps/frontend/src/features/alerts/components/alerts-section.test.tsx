import { fireEvent, render, screen, within } from "@/test/render";
import { MemoryRouter, useLocation } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { PrivacyContext } from "@/context/privacy-context";

import type { Alert, AlertsReport } from "../types";
import { AlertsSection } from "./alerts-section";

const mocks = vi.hoisted(() => ({
  report: undefined as unknown,
  isLoading: false,
  dismiss: vi.fn(),
  restore: vi.fn(),
}));

vi.mock("../hooks/use-alerts", () => ({
  useAlerts: () => ({
    data: mocks.report,
    isLoading: mocks.isLoading,
    error: null,
    refetch: vi.fn(),
  }),
  useDismissAlert: () => ({ mutate: mocks.dismiss, isPending: false, variables: undefined }),
  useRestoreAlert: () => ({ mutate: mocks.restore, isPending: false, variables: undefined }),
  useAlertSettings: () => ({ data: undefined, isLoading: true }),
  useUpdateAlertSettings: () => ({ mutate: vi.fn(), isPending: false }),
}));

function alert(overrides: Partial<Alert>): Alert {
  return {
    id: "low_balance:checking",
    kind: "low_balance",
    severity: "ERROR",
    code: "below_zero",
    subject: "Checking",
    subjectId: "checking",
    figure: -240.5,
    unit: "amount",
    reference: 0,
    currency: "EUR",
    date: "2027-03-12",
    link: "/?tab=treasury",
    message: "",
    watchValue: -240.5,
    ...overrides,
  };
}

const LOW = alert({});
const UNUSUAL = alert({
  id: "unusual_spending:leisure:2026-11",
  kind: "unusual_spending",
  severity: "WARNING",
  code: "above_median",
  subject: "Leisure",
  figure: 450,
  reference: 200,
  date: undefined,
  month: "2026-11",
  link: "/?tab=spending",
});
const STALE = alert({
  id: "stale_account:broker",
  kind: "stale_account",
  severity: "INFO",
  code: "no_update",
  subject: "Broker",
  figure: 57,
  unit: "days",
  reference: 45,
  currency: undefined,
  date: "2026-10-23",
  link: "/accounts/broker",
});
const CONCENTRATION = alert({
  id: "concentration:asset-1",
  kind: "concentration",
  severity: "INFO",
  code: "above_share",
  subject: "World ETF",
  figure: 34,
  unit: "percent",
  reference: 20,
  currency: undefined,
  date: undefined,
  link: "/holdings/asset-1",
});

function report(overrides: Partial<AlertsReport> = {}): AlertsReport {
  const alerts = overrides.alerts ?? [LOW, UNUSUAL, STALE];
  return {
    computedAt: "2026-12-19T08:30:00Z",
    baseCurrency: "EUR",
    alerts,
    dismissed: [],
    counts: {
      error: alerts.filter((a) => a.severity === "ERROR").length,
      warning: alerts.filter((a) => a.severity === "WARNING").length,
      info: alerts.filter((a) => a.severity === "INFO").length,
    },
    unavailable: [],
    pending: false,
    ...overrides,
  };
}

function Location() {
  const location = useLocation();
  return <div data-testid="location">{`${location.pathname}${location.search}`}</div>;
}

function renderSection(hidden = false) {
  return render(
    <MemoryRouter initialEntries={["/health"]}>
      <PrivacyContext.Provider
        value={{ isBalanceHidden: hidden, toggleBalanceVisibility: vi.fn() }}
      >
        <AlertsSection />
        <Location />
      </PrivacyContext.Provider>
    </MemoryRouter>,
  );
}

describe("AlertsSection", () => {
  beforeEach(() => {
    mocks.report = report();
    mocks.isLoading = false;
    mocks.dismiss.mockReset();
    mocks.restore.mockReset();
  });

  it("groups the alerts by severity, the most severe first", () => {
    renderSection();
    const headings = ["Important", "Worth watching", "For information"].map((label) =>
      screen.getByText(label),
    );
    for (let i = 1; i < headings.length; i++) {
      expect(
        headings[i - 1].compareDocumentPosition(headings[i]) & Node.DOCUMENT_POSITION_FOLLOWING,
      ).toBeTruthy();
    }
    expect(screen.getByText(/Checking would go below/)).toBeInTheDocument();
    expect(screen.getByText("Unusual Leisure spending in November 2026")).toBeInTheDocument();
    expect(screen.getByText("Broker has not been updated for 57 days")).toBeInTheDocument();
  });

  it("shows amounts with their currency, and hides them when balances are hidden", () => {
    const { unmount } = renderSection();
    expect(screen.getByText("Lowest projected balance: -€240.50")).toBeInTheDocument();
    unmount();

    renderSection(true);
    expect(screen.getByText("Lowest projected balance: ••••")).toBeInTheDocument();
    expect(screen.queryByText(/240/)).not.toBeInTheDocument();
  });

  it("opens the screen that shows the figure", () => {
    renderSection();
    fireEvent.click(screen.getByText("Unusual Leisure spending in November 2026"));
    expect(screen.getByTestId("location")).toHaveTextContent("/?tab=spending");
  });

  it("marks an alert as seen without opening it", () => {
    renderSection();
    const row = screen.getByRole("link", { name: /Broker has not been updated/ });
    fireEvent.click(within(row).getByRole("button", { name: "Mark as seen" }));
    expect(mocks.dismiss).toHaveBeenCalledWith("stale_account:broker");
    expect(screen.getByTestId("location")).toHaveTextContent("/health");
  });

  it("lists the seen alerts on demand and shows one again", () => {
    mocks.report = report({ alerts: [LOW], dismissed: [STALE] });
    renderSection();
    expect(screen.queryByText(/Broker has not been updated/)).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Seen alerts: 1" }));
    const row = screen.getByRole("link", { name: /Broker has not been updated/ });
    fireEvent.click(within(row).getByRole("button", { name: "Show again" }));
    expect(mocks.restore).toHaveBeenCalledWith("stale_account:broker");
  });

  it("says when there is nothing to report, and which checks could not run", () => {
    mocks.report = report({ alerts: [], unavailable: ["concentration"] });
    renderSection();
    expect(screen.getByText("No alerts at the moment.")).toBeInTheDocument();
    expect(screen.getByText("Not checked this time: Concentration.")).toBeInTheDocument();
  });

  it("shows a share even when balances are hidden", () => {
    mocks.report = report({ alerts: [CONCENTRATION] });
    renderSection(true);
    expect(screen.getByText("World ETF is 34% of your investments")).toBeInTheDocument();
  });
});
