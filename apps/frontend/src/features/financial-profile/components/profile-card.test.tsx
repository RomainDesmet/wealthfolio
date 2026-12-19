import { fireEvent, render, screen } from "@/test/render";
import { MemoryRouter } from "react-router-dom";
import { describe, expect, it, vi } from "vitest";

import { debt, loan, profile } from "../test/fixtures";
import type { FinancialProfile } from "../types";
import { ProfileView } from "./profile-card";

function show(
  value: FinancialProfile | undefined,
  props: { onOpenAllocation?: () => void; narrowedScope?: boolean; isLoading?: boolean } = {},
) {
  return render(
    <MemoryRouter>
      <ProfileView profile={value} isLoading={props.isLoading ?? false} {...props} />
    </MemoryRouter>,
  );
}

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
