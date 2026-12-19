import { render, screen } from "@/test/render";
import { MemoryRouter } from "react-router-dom";
import { afterEach, describe, expect, it } from "vitest";

import { PrivacyProvider } from "@/context/privacy-context";

import { debt, INCOME, loan } from "../test/fixtures";
import type { DebtRatio } from "../types";
import { DebtRatioView } from "./debt-ratio-card";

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
  it("stays calm without any liability, and says what the ratio would rest on", () => {
    show(debt());
    expect(screen.getByText("No debt recorded — debt ratio 0%")).toBeInTheDocument();
    expect(screen.getByTestId("debt-ratio-none")).toHaveTextContent("€4,000.00");
    expect(screen.getByText("your tracked spending accounts")).toBeInTheDocument();
    expect(screen.queryByRole("meter")).not.toBeInTheDocument();
  });

  it("points to the spending settings when no income is known", () => {
    show(debt({ income: null }));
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
        income: { ...INCOME, monthlyAverage: 0, total: 0 },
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

  it("tells liabilities tracked by hand apart from loans with a schedule", () => {
    show(
      debt({
        // As the service sends it: nothing to pay is a 0 % ratio.
        ratio: 0,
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
    expect(screen.getByTestId("debt-ratio-value")).toHaveTextContent("0.0%");
    expect(
      screen.getByText("None of your liabilities has a payment schedule to count."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /Credit card/ })).toHaveTextContent("No schedule");
  });

  it("hides every amount when balances are hidden", () => {
    localStorage.setItem("privacy-settings", "true");
    show(debt({ ratio: 0.3, monthlyPayments: 1200, remainingCapital: 150000, loans: [loan()] }));
    expect(screen.getByTestId("debt-ratio-card")).not.toHaveTextContent("€");
    expect(screen.getByTestId("debt-ratio-value")).toHaveTextContent("30.0%");
    expect(screen.getAllByText(/••••/).length).toBeGreaterThan(0);
  });
});
