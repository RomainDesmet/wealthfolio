import { fireEvent, render, screen, within } from "@/test/render";
import { MemoryRouter } from "react-router-dom";
import { afterEach, describe, expect, it, vi } from "vitest";

import { PrivacyProvider } from "@/context/privacy-context";

import { debt, INCOME, loan } from "../test/fixtures";
import type { DebtRatio } from "../types";
import { DebtRatioView } from "./debt-ratio-card";

// The picker reads and saves the treasury settings; its own test covers it.
vi.mock("./income-categories-picker", () => ({
  IncomeCategoriesPicker: () => <div data-testid="income-categories-picker" />,
}));

function show(value: DebtRatio) {
  return render(
    <MemoryRouter>
      <PrivacyProvider>
        <DebtRatioView debt={value} />
      </PrivacyProvider>
    </MemoryRouter>,
  );
}

afterEach(() => localStorage.clear());

describe("DebtRatioView", () => {
  it("leaves the tab's own empty state alone without any liability", () => {
    const { container } = show(debt({ ratio: 0 }));
    expect(container).toBeEmptyDOMElement();
  });

  it("points to the spending settings when no income is known", () => {
    show(debt({ income: null, monthlyPayments: 930, loans: [loan()] }));
    expect(screen.getByRole("link", { name: "Spending settings" })).toHaveAttribute(
      "href",
      "/settings/spending",
    );
  });

  it("shows the ratio, its parts, the reference and each loan", () => {
    show(
      debt({
        ratio: 0.3075,
        monthlyPayments: 1230,
        remainingCapital: 162000,
        loans: [
          loan(),
          loan({
            id: "car",
            name: "Car loan",
            liabilityType: "auto_loan",
            remainingCapital: 12000,
            paymentAmount: 300,
            escrowAmount: 0,
            monthlyPayment: 300,
            annualRate: null,
            endDate: "2028-03-01",
          }),
          loan({ id: "old", name: "Old loan", status: "ended", remainingCapital: 0 }),
        ],
      }),
    );
    expect(screen.getByTestId("debt-ratio-value")).toHaveTextContent("30.8%");
    expect(screen.getByText("reference 35%")).toBeInTheDocument();
    expect(screen.getByText("€1,230.00/month")).toBeInTheDocument();
    expect(screen.getByText("€4,000.00/month")).toBeInTheDocument();
    expect(screen.getByText("€162,000.00")).toBeInTheDocument();
    expect(screen.getByRole("meter")).toHaveAttribute("aria-valuenow", "31");

    const home = screen.getByRole("link", { name: /Home loan/ });
    expect(home).toHaveAttribute("href", "/holdings/home");
    expect(home).toHaveTextContent("3.2%");
    expect(home).toHaveTextContent("€930.00per month");
    expect(screen.getByRole("link", { name: /Car loan/ })).toHaveTextContent("ends Mar 2028");
    // Paid off: counted, not listed.
    expect(screen.queryByRole("link", { name: /Old loan/ })).not.toBeInTheDocument();
    expect(screen.getByText("Loans paid off, not counted: 1.")).toBeInTheDocument();
  });

  it("warns softly past the reference", () => {
    show(debt({ ratio: 0.42, monthlyPayments: 1680, remainingCapital: 150000, loans: [loan()] }));
    expect(screen.getByTestId("debt-ratio-value")).toHaveTextContent("42.0%");
    expect(screen.getByRole("meter").firstElementChild).toHaveClass("bg-warning");
  });

  it("explains a ratio it cannot compute for want of income", () => {
    show(
      debt({
        monthlyPayments: 930,
        remainingCapital: 150000,
        income: { ...INCOME, monthly: 0 },
        loans: [loan()],
      }),
    );
    expect(screen.getByTestId("debt-ratio-value")).toHaveTextContent("—");
    expect(
      screen.getByText(
        "No income recorded from January 2025 to December 2025: the ratio cannot be computed.",
      ),
    ).toBeInTheDocument();
  });

  it("does not read 0 % while liabilities are owed with no payment known", () => {
    show(
      debt({
        // As the service sends it: open liabilities with no payment are not measured.
        ratio: null,
        remainingCapital: 2000,
        loans: [
          loan({
            id: "card",
            name: "Credit card",
            liabilityType: "credit_card",
            status: "noSchedule",
            remainingCapital: 2000,
            paymentAmount: null,
            escrowAmount: 0,
            frequency: null,
            monthlyPayment: null,
            annualRate: null,
            endDate: null,
          }),
        ],
      }),
    );
    expect(screen.getByTestId("debt-ratio-value")).toHaveTextContent("—");
    expect(screen.getByText("not measured")).toBeInTheDocument();
    expect(screen.getByTestId("debt-ratio-state")).toHaveTextContent(
      "Not measured: none of your open liabilities has a known payment",
    );
    expect(screen.queryByTestId("debt-ratio-fill")).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: /Credit card/ })).toHaveTextContent("No schedule");
  });

  it("reads 0 % once every loan is paid off", () => {
    show(debt({ ratio: 0, loans: [loan({ status: "ended", remainingCapital: 0 })] }));
    expect(screen.getByTestId("debt-ratio-value")).toHaveTextContent("0.0%");
    expect(screen.getByTestId("debt-ratio-state")).toHaveTextContent(
      "Your loans are paid off: no payment left to count.",
    );
  });

  it("hides every amount and the ratio when balances are hidden", () => {
    localStorage.setItem("privacy-settings", "true");
    show(debt({ ratio: 0.3, monthlyPayments: 1200, remainingCapital: 150000, loans: [loan()] }));
    expect(screen.getByTestId("debt-ratio-card")).not.toHaveTextContent("€");
    expect(screen.getByTestId("debt-ratio-value")).toHaveTextContent("••••");
    expect(screen.getByTestId("debt-ratio-card")).not.toHaveTextContent("30.0%");
    expect(screen.queryByTestId("debt-ratio-fill")).not.toBeInTheDocument();
    expect(screen.getByRole("meter")).not.toHaveAttribute("aria-valuenow");
  });

  it("lists each month's income on hover, the ones far from the median marked", async () => {
    const months = INCOME.months.map((month) =>
      month.month === "2025-03" ? { ...month, income: 34000, totalIncome: 34000 } : month,
    );
    show(
      debt({
        ratio: 0.2325,
        monthlyPayments: 930,
        remainingCapital: 150000,
        income: { ...INCOME, months },
        loans: [loan()],
      }),
    );
    fireEvent.mouseEnter(screen.getByTestId("debt-ratio-income"));
    fireEvent.focus(screen.getByTestId("debt-ratio-income"));
    const list = await screen.findByTestId("debt-income-months");
    expect(within(list).getAllByText("€4,000.00")).toHaveLength(11);
    expect(within(list).getByText("€34,000.00")).toHaveAttribute("data-unusual", "true");
    expect(
      screen.getByText(/Income received on your accounts \(after tax withheld at source\)/),
    ).toBeInTheDocument();
  });

  it("includes the taxes and insurance in the scheduled payment it shows", async () => {
    show(debt({ ratio: 0.2325, monthlyPayments: 930, remainingCapital: 150000, loans: [loan()] }));
    const cell = screen.getByText("per month").closest("div")!.parentElement!;
    fireEvent.mouseEnter(cell);
    fireEvent.focus(cell);
    expect(await screen.findByText(/€930\.00 each month\./)).toBeInTheDocument();
  });
});
