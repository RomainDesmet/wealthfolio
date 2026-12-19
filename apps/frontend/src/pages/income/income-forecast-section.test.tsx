import type { PassiveIncomeForecast, PassiveIncomeMonth, PassiveIncomePayment } from "@/lib/types";
import { findTooltip } from "@/test/tooltip";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { TooltipProvider } from "@wealthfolio/ui";
import { cloneElement, isValidElement, type ReactNode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { accountRows, paymentBasis } from "./income-forecast-data";
import { IncomeForecastSection } from "./income-forecast-section";

const mocks = vi.hoisted(() => ({
  useQuery: vi.fn(),
  getIncomeForecast: vi.fn(),
  isBalanceHidden: false,
}));

vi.mock("@/adapters", () => ({ getIncomeForecast: mocks.getIncomeForecast }));
vi.mock("@tanstack/react-query", () => ({ useQuery: mocks.useQuery }));
vi.mock("@/hooks/use-balance-privacy", () => ({
  useBalancePrivacy: () => ({ isBalanceHidden: mocks.isBalanceHidden }),
}));
// jsdom has no layout: give the chart a fixed size so Recharts draws it.
vi.mock("recharts", async (importOriginal) => {
  const actual = await importOriginal<typeof import("recharts")>();
  return {
    ...actual,
    ResponsiveContainer: ({ children }: { children: ReactNode }) =>
      isValidElement(children)
        ? cloneElement(children as React.ReactElement<{ width: number; height: number }>, {
            width: 800,
            height: 300,
          })
        : null,
  };
});

const MONTHS = [
  "2026-12",
  "2027-01",
  "2027-02",
  "2027-03",
  "2027-04",
  "2027-05",
  "2027-06",
  "2027-07",
  "2027-08",
  "2027-09",
  "2027-10",
  "2027-11",
];

function payment(overrides: Partial<PassiveIncomePayment>): PassiveIncomePayment {
  return {
    date: "2026-12-31",
    dateIsPayment: true,
    source: "interest",
    status: "estimated",
    amountIsKnown: false,
    cadence: "yearly",
    accountId: "savings",
    accountName: "Savings account",
    assetId: null,
    symbol: null,
    label: "Interest",
    amount: 120,
    nativeAmount: 120,
    nativeCurrency: "EUR",
    exDate: null,
    amountPerShare: null,
    quantity: null,
    pastMin: 100,
    pastMax: 140,
    pastPayments: 2,
    amountFromLast: false,
    recurrenceId: "rec-1",
    ...overrides,
  };
}

function forecastOf(payments: PassiveIncomePayment[]): PassiveIncomeForecast {
  const months: PassiveIncomeMonth[] = MONTHS.map((month) => {
    const row = {
      month,
      interestConfirmed: 0,
      interestEstimated: 0,
      dividendsConfirmed: 0,
      dividendsEstimated: 0,
      total: 0,
    };
    for (const p of payments.filter((p) => p.date.startsWith(month))) {
      const key = `${p.source === "interest" ? "interest" : "dividends"}${
        p.status === "confirmed" ? "Confirmed" : "Estimated"
      }` as const;
      row[key] += p.amount;
      row.total += p.amount;
    }
    return row;
  });
  const sum = (filter: (p: PassiveIncomePayment) => boolean) =>
    payments.filter(filter).reduce((total, p) => total + p.amount, 0);
  return {
    baseCurrency: "EUR",
    startDate: "2026-12-20",
    endDate: "2027-11-30",
    months,
    payments,
    total: sum(() => true),
    interestTotal: sum((p) => p.source === "interest"),
    dividendsTotal: sum((p) => p.source === "dividend"),
    confirmedTotal: sum((p) => p.status === "confirmed"),
    interestHistoryCount: payments.length,
    holdingsChecked: 1,
    dividendLookupsFailed: [],
    calculationQuality: { missingFxTransactions: 0, missingFxCurrencies: [] },
  };
}

const QUARTERLY = payment({
  date: "2027-01-15",
  source: "dividend",
  status: "confirmed",
  amountIsKnown: true,
  cadence: "quarterly",
  accountId: "broker",
  accountName: "Brokerage",
  assetId: "asset-1",
  symbol: "EXMPL",
  label: "Example Corp",
  amount: 25,
  nativeAmount: 25,
  exDate: "2026-12-31",
  amountPerShare: 0.5,
  quantity: 50,
  pastMin: null,
  pastMax: null,
  pastPayments: 8,
  recurrenceId: null,
});

function renderSection(data: PassiveIncomeForecast | undefined, isLoading = false) {
  mocks.useQuery.mockReturnValue({ data, isLoading, error: null });
  return render(
    <TooltipProvider>
      <IncomeForecastSection accountFilter={{ type: "all" }} />
    </TooltipProvider>,
  );
}

describe("IncomeForecastSection", () => {
  beforeEach(() => {
    mocks.isBalanceHidden = false;
    mocks.useQuery.mockReset();
  });

  it("asks the forecast for the page's scope", () => {
    renderSection(forecastOf([]));
    expect(mocks.useQuery).toHaveBeenCalledWith(
      expect.objectContaining({ queryKey: ["incomeForecast", { type: "all" }] }),
    );
  });

  it("shows the twelve-month total, how much is confirmed, and the payments in date order", () => {
    renderSection(forecastOf([payment({}), QUARTERLY]));

    expect(screen.getByTestId("forecast-total")).toHaveTextContent("€145.00");
    expect(screen.getByText("including €25.00 confirmed")).toBeInTheDocument();

    const rows = within(screen.getByTestId("income-forecast-payments")).getAllByRole("listitem");
    expect(rows).toHaveLength(2);
    expect(rows[0]).toHaveTextContent("Savings account");
    expect(rows[0]).toHaveTextContent("Interest · yearly");
    expect(rows[0]).toHaveTextContent("≈ €120.00");
    expect(rows[0]).toHaveTextContent("Estimated");
    expect(rows[1]).toHaveTextContent("Example Corp");
    expect(rows[1]).toHaveTextContent("Brokerage · quarterly");
    expect(rows[1]).toHaveTextContent("Confirmed");
    expect(rows[1]).not.toHaveTextContent("≈");
  });

  it("explains an estimate and a confirmation in the row's tooltip", async () => {
    const user = userEvent.setup();
    renderSection(forecastOf([payment({}), QUARTERLY]));
    const rows = within(screen.getByTestId("income-forecast-payments")).getAllByRole("listitem");

    await user.hover(rows[0]);
    expect(await findTooltip()).toHaveTextContent(
      "Estimated from past payments, which ranged from €100.00 to €140.00.",
    );
    await user.unhover(rows[0]);

    await user.hover(rows[1]);
    const tooltip = await findTooltip();
    await vi.waitFor(() => expect(tooltip).toHaveTextContent("Ex-dividend date passed"));
    expect(tooltip).toHaveTextContent("50 × €0.50");
    expect(tooltip).toHaveTextContent("€25.00");
  });

  it("hides every amount when balances are hidden", () => {
    mocks.isBalanceHidden = true;
    renderSection(forecastOf([payment({}), QUARTERLY]));
    expect(screen.getByTestId("forecast-total")).toHaveTextContent("••••");
    expect(screen.getByTestId("income-forecast-chart")).not.toHaveTextContent("€");
    expect(screen.getByTestId("income-forecast-upcoming")).not.toHaveTextContent("€");
  });

  it("offers the account lens only when several accounts pay", () => {
    const { unmount } = renderSection(forecastOf([payment({})]));
    expect(screen.queryByRole("button", { name: "By account" })).not.toBeInTheDocument();
    unmount();
    renderSection(forecastOf([payment({}), QUARTERLY]));
    expect(screen.getByRole("button", { name: "By account" })).toBeInTheDocument();
  });

  it("says why nothing is expected", () => {
    const empty = forecastOf([]);
    renderSection(empty);
    expect(screen.getByText("No passive income expected")).toBeInTheDocument();
    expect(screen.getByText(/once interest is recorded on a regular rhythm/)).toBeInTheDocument();
    expect(screen.getByText("No payment expected in the next 12 months.")).toBeInTheDocument();

    renderSection({ ...empty, interestHistoryCount: 3 });
    expect(
      screen.getByText(/but not on a recognised rhythm \(weekly, monthly, quarterly/),
    ).toBeInTheDocument();
  });

  it("says a yearly interest is expected at its latest payment", async () => {
    const user = userEvent.setup();
    renderSection(forecastOf([payment({ amountFromLast: true })]));
    const row = within(screen.getByTestId("income-forecast-payments")).getByRole("listitem");
    await user.hover(row);
    expect(await findTooltip()).toHaveTextContent(
      "Estimated from the latest payment; past payments ranged from €100.00 to €140.00.",
    );
  });

  it("names the currencies the forecast could not convert", () => {
    renderSection({
      ...forecastOf([payment({})]),
      calculationQuality: { missingFxTransactions: 2, missingFxCurrencies: ["USD"] },
    });
    expect(screen.getByRole("alert")).toHaveTextContent(
      "Income in USD is left out of the totals because there is no exchange rate to EUR.",
    );
  });

  it("names the holdings whose dividends could not be looked up", () => {
    renderSection({ ...forecastOf([payment({})]), dividendLookupsFailed: ["ABC", "XYZ"] });
    expect(
      screen.getByText("Dividend history unavailable for ABC, XYZ: not counted."),
    ).toBeInTheDocument();
  });

  it("shows only the first payments until asked for all", async () => {
    const user = userEvent.setup();
    const monthly = MONTHS.map((month) =>
      payment({ date: `${month}-28`, cadence: "monthly", amount: 10, recurrenceId: "rec-m" }),
    );
    renderSection(forecastOf(monthly));
    const list = screen.getByTestId("income-forecast-payments");
    expect(within(list).getAllByRole("listitem")).toHaveLength(6);
    await user.click(screen.getByRole("button", { name: "Show all 12" }));
    expect(within(list).getAllByRole("listitem")).toHaveLength(12);
  });
});

describe("forecast data helpers", () => {
  it("splits each month by account, biggest account first", () => {
    const { accounts, rows } = accountRows(forecastOf([payment({}), QUARTERLY]));
    expect(accounts.map((a) => a.id)).toEqual(["savings", "broker"]);
    expect(rows[0]).toMatchObject({ month: "2026-12", savings: 120, broker: 0 });
    expect(rows[1]).toMatchObject({ month: "2027-01", savings: 0, broker: 25 });
  });

  it("tells an announced date from a passed ex-date and from an estimate", () => {
    expect(paymentBasis(QUARTERLY)).toEqual({ key: "ex_date_passed" });
    expect(paymentBasis({ ...QUARTERLY, amountIsKnown: false })).toEqual({ key: "announced" });
    expect(paymentBasis({ ...QUARTERLY, status: "estimated" })).toEqual({
      key: "estimate_dividend",
    });
    expect(paymentBasis(payment({ pastMin: 120, pastMax: 120 }))).toEqual({
      key: "estimate_interest",
    });
    expect(paymentBasis(payment({ status: "confirmed" }))).toEqual({ key: "recorded" });
    expect(paymentBasis(payment({ amountFromLast: true }))).toEqual({
      key: "estimate_interest_last_range",
      min: 100,
      max: 140,
    });
    expect(paymentBasis(payment({ amountFromLast: true, pastMin: 9, pastMax: 9 }))).toEqual({
      key: "estimate_interest_last",
    });
  });
});
