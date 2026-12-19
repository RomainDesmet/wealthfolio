import { fireEvent, render, screen } from "@/test/render";
import { MemoryRouter } from "react-router-dom";
import { afterEach, describe, expect, it, vi } from "vitest";

import { PrivacyProvider } from "@/context/privacy-context";

import { debt, loan, profile } from "../test/fixtures";
import type { FinancialProfile } from "../types";
import { ProfileView } from "./profile-card";

function show(
  value: FinancialProfile | undefined,
  props: {
    onOpenAllocation?: () => void;
    onOpenConcentration?: () => void;
    narrowedScope?: boolean;
    isLoading?: boolean;
  } = {},
) {
  return render(
    <MemoryRouter>
      <PrivacyProvider>
        <ProfileView profile={value} isLoading={props.isLoading ?? false} {...props} />
      </PrivacyProvider>
    </MemoryRouter>,
  );
}

afterEach(() => localStorage.clear());

describe("ProfileView", () => {
  it("shows one line per figure, each leading to its screen", () => {
    const onOpenAllocation = vi.fn();
    show(profile(), { onOpenAllocation });

    const allocation = screen.getByTestId("profile-allocation");
    expect(allocation).toHaveTextContent("Equities60%");
    expect(allocation).toHaveTextContent("Crypto10%");
    fireEvent.click(allocation);
    expect(onOpenAllocation).toHaveBeenCalledTimes(1);

    const risk = screen.getByTestId("profile-risk");
    expect(risk).toHaveTextContent("Volatility 12.4%");
    expect(risk).toHaveTextContent("-8.3%");
    expect(risk).toHaveAttribute("href", "/insights?tab=performance");

    const reserve = screen.getByTestId("profile-reserve");
    expect(reserve).toHaveTextContent("7.4 months");
    expect(reserve).toHaveAttribute("href", "/dashboard?tab=treasury");

    const debtLine = screen.getByTestId("profile-debt");
    expect(debtLine).toHaveTextContent("0% · no debt");
    expect(debtLine).toHaveAttribute("href", "/holdings?tab=liabilities");

    expect(screen.getByTestId("profile-concentration")).toHaveTextContent(
      "≈ 6.3 lines of equal weight",
    );
  });

  it("shows the debt ratio against the reference", () => {
    show(
      profile({
        debt: debt({ ratio: 0.2325, monthlyPayments: 930, loans: [loan()] }),
      }),
    );
    expect(screen.getByTestId("profile-debt")).toHaveTextContent("23.3% · reference 35%");
  });

  it("says what it could not measure instead of inventing a figure", () => {
    show(
      profile({
        allocation: null,
        risk: null,
        reserve: null,
        concentration: null,
        debt: debt({ income: null, monthlyPayments: 930, loans: [loan()] }),
      }),
    );
    expect(screen.getByTestId("profile-allocation")).toHaveTextContent("Nothing held");
    expect(screen.getByTestId("profile-risk")).toHaveTextContent("Not measured");
    expect(screen.getByTestId("profile-reserve")).toHaveTextContent("Not measured");
    expect(screen.getByTestId("profile-concentration")).toHaveTextContent("Not measured");
    expect(screen.getByTestId("profile-debt")).toHaveTextContent("No income to compare");
  });

  it("says not measured, never 0 %, while debts are owed with no payment known", () => {
    show(
      profile({
        debt: debt({
          ratio: null,
          remainingCapital: 4000,
          loans: [loan({ status: "noSchedule", monthlyPayment: null, paymentAmount: null })],
        }),
      }),
    );
    expect(screen.getByTestId("profile-debt")).toHaveTextContent("Not measured");
    expect(screen.getByTestId("profile-debt")).not.toHaveTextContent("0%");
  });

  it("leaves the debt line alone when the liabilities cannot be read", () => {
    show(profile({ debt: null }));
    expect(screen.getByTestId("profile-debt")).toHaveTextContent("Not measured");
    expect(screen.getByTestId("profile-reserve")).toHaveTextContent("7.4 months");
  });

  it("reads 0 % with loans all paid off", () => {
    show(
      profile({
        debt: debt({ ratio: 0, loans: [loan({ status: "ended", remainingCapital: 0 })] }),
      }),
    );
    expect(screen.getByTestId("profile-debt")).toHaveTextContent("0% · loans paid off");
  });

  it("hides the debt ratio when balances are hidden", () => {
    localStorage.setItem("privacy-settings", "true");
    show(profile({ debt: debt({ ratio: 0.2325, monthlyPayments: 930, loans: [loan()] }) }));
    expect(screen.getByTestId("profile-debt")).toHaveTextContent("•••• · reference 35%");
    expect(screen.getByTestId("profile-debt")).not.toHaveTextContent("23.3%");
  });

  it("hides the share of the largest lines when balances are hidden", async () => {
    localStorage.setItem("privacy-settings", "true");
    show(profile());
    fireEvent.focus(screen.getByTestId("profile-concentration"));
    expect(
      await screen.findByText("Invested lines (cash left out): 14. The 10 largest make up ••••."),
    ).toBeInTheDocument();
  });

  it("opens the concentration card it is given, else the holdings", () => {
    const onOpenConcentration = vi.fn();
    show(profile(), { onOpenConcentration });
    fireEvent.click(screen.getByTestId("profile-concentration"));
    expect(onOpenConcentration).toHaveBeenCalledTimes(1);
  });

  it("links the concentration to the holdings without a card to show", () => {
    show(profile());
    expect(screen.getByTestId("profile-concentration")).toHaveAttribute("href", "/holdings");
  });

  it("says why the reserve is not measured yet", async () => {
    show(
      profile({
        reserve: {
          monthsCovered: null,
          cash: 1000,
          averageMonthlySpending: 0,
          averageFrom: null,
          averageTo: null,
        },
      }),
    );
    const reserve = screen.getByTestId("profile-reserve");
    expect(reserve).toHaveTextContent("Not measured");
    fireEvent.focus(reserve);
    expect(
      await screen.findByText(
        "Not measured yet: it takes at least one complete month of spending on your tracked accounts.",
      ),
    ).toBeInTheDocument();
  });

  it("says it reads every account when the Overview is narrowed", () => {
    show(profile(), { narrowedScope: true });
    expect(screen.getByText("All your accounts")).toBeInTheDocument();
  });

  it("waits with placeholders while loading", () => {
    show(undefined, { isLoading: true });
    expect(screen.queryByTestId("profile-risk")).not.toBeInTheDocument();
    expect(screen.getByTestId("financial-profile-card")).toBeInTheDocument();
  });
});
