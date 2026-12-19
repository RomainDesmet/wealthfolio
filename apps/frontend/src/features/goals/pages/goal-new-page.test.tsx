import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider, useMutation } from "@tanstack/react-query";
import { FormattingProvider } from "@wealthfolio/ui";
import { Activity } from "react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { afterEach, expect, it, vi } from "vitest";
import GoalNewPage from "./goal-new-page";
import type { RetirementPlan } from "../retirement-planner/types";

const mocks = vi.hoisted(() => ({
  settings: null as { timezone: string; baseCurrency: string } | null,
  mutate: vi.fn(),
  // Swapped for a real save in tests that need one.
  useCreateGoalFlow: null as null | (() => unknown),
  monthlySpending: null as null | {
    averageMonthlySpending: number;
    averageFrom: string | null;
    averageTo: string | null;
    currency: string;
  },
  // The backend's defaults; undefined while they load.
  annualReturns: undefined as Record<string, number> | undefined,
  insightsRequests: 0,
}));

const BACKEND_RETURNS = {
  emergency_fund: 0.02,
  project: 0.02,
  home: 0.03,
  education: 0.04,
  custom_save_up: 0.05,
};

vi.mock("@/lib/settings-provider", () => ({
  useSettingsContext: () => ({ settings: mocks.settings }),
}));
vi.mock("../hooks/use-goals", () => ({ useGoals: () => ({ goals: [] }) }));
vi.mock("@/hooks/use-balance-privacy", () => ({
  useBalancePrivacy: () => ({ isBalanceHidden: false }),
}));
vi.mock("../hooks/use-goal-insights", () => ({
  useGoalDefaults: () => ({
    data: mocks.annualReturns
      ? { monthlySpending: mocks.monthlySpending, annualReturns: mocks.annualReturns }
      : undefined,
  }),
  useGoalsInsights: () => {
    mocks.insightsRequests += 1;
    return { data: undefined };
  },
}));
vi.mock("../hooks/use-create-goal-flow", () => ({
  useCreateGoalFlow: () =>
    mocks.useCreateGoalFlow?.() ?? { mutate: mocks.mutate, isPending: false },
}));

afterEach(() => {
  vi.useRealTimers();
  mocks.settings = null;
  mocks.mutate.mockClear();
  mocks.useCreateGoalFlow = null;
  mocks.monthlySpending = null;
  mocks.annualReturns = BACKEND_RETURNS;
  mocks.insightsRequests = 0;
});

mocks.annualReturns = BACKEND_RETURNS;

interface CreatedGoal {
  goal: { goalType: string; targetAmount?: number; targetDate?: string };
  initialPlan: { planKind: string; settingsJson: string };
}

function renderNewPage() {
  return render(
    <MemoryRouter>
      <FormattingProvider locale="en-US">
        <GoalNewPage />
      </FormattingProvider>
    </MemoryRouter>,
  );
}

it("sizes an emergency fund in months of the Treasury tab's average spending", () => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-01-15T12:00:00Z"));
  mocks.settings = { timezone: "UTC", baseCurrency: "EUR" };
  mocks.monthlySpending = {
    averageMonthlySpending: 1850.5,
    averageFrom: "2025-01",
    averageTo: "2025-12",
    currency: "EUR",
  };
  renderNewPage();

  fireEvent.click(screen.getByText("Emergency fund", { exact: true }));
  // No amount to type: the target follows the months.
  expect(screen.queryByLabelText("Target amount")).not.toBeInTheDocument();
  expect(screen.getByTestId("emergency-fund-target")).toHaveTextContent("€11,103");
  fireEvent.change(screen.getByLabelText("Months of spending"), { target: { value: "3" } });
  expect(screen.getByTestId("emergency-fund-target")).toHaveTextContent("€5,552");

  fireEvent.click(screen.getByRole("button", { name: "Create Goal" }));
  const created = mocks.mutate.mock.calls[0][0] as CreatedGoal;
  expect(created.goal).toMatchObject({
    goalType: "emergency_fund",
    targetAmount: 5551.5,
    targetDate: "2027-01-15",
  });
  expect(created.initialPlan.planKind).toBe("save_up");
  expect(JSON.parse(created.initialPlan.settingsJson)).toEqual({
    targetDate: "2027-01-15",
    targetAmount: 5551.5,
    monthlyContribution: 0,
    expectedAnnualReturn: 0.02,
    reserveMonths: 3,
  });
});

it("asks an emergency fund's amount while no month of spending is known", () => {
  mocks.settings = { timezone: "UTC", baseCurrency: "EUR" };
  renderNewPage();
  fireEvent.click(screen.getByText("Emergency fund", { exact: true }));
  expect(screen.getByLabelText("Target amount")).toBeInTheDocument();
  expect(
    screen.getByText("No complete month of spending yet: the amount entered is the target."),
  ).toBeInTheDocument();
});

it("starts a project with a save-up plan the status can be computed from", () => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-01-15T12:00:00Z"));
  mocks.settings = { timezone: "UTC", baseCurrency: "EUR" };
  renderNewPage();

  fireEvent.click(screen.getByText("Project", { exact: true }));
  // 8,000 over 24 months, from zero.
  expect(
    screen.getByText("Starting from zero, about €334 a month reaches the target by the date."),
  ).toBeInTheDocument();
  const rate = screen.getByLabelText("Assumed annual return");
  fireEvent.change(rate, { target: { value: "80" } });
  expect(screen.getByRole("button", { name: "Create Goal" })).toBeDisabled();
  fireEvent.change(rate, { target: { value: "3,5" } });
  fireEvent.click(screen.getByRole("button", { name: "Create Goal" }));

  const created = mocks.mutate.mock.calls[0][0] as CreatedGoal;
  expect(created.goal).toMatchObject({ goalType: "project", targetAmount: 8000 });
  expect(JSON.parse(created.initialPlan.settingsJson)).toEqual({
    targetDate: "2028-01-15",
    targetAmount: 8000,
    monthlyContribution: 0,
    expectedAnnualReturn: 0.035,
  });
});

it("computes no goal's insight, only the light defaults", () => {
  renderNewPage();
  fireEvent.click(screen.getByText("Project", { exact: true }));
  expect(mocks.insightsRequests).toBe(0);
});

it("starts from the backend's default return, also when it arrives after the choice", () => {
  mocks.settings = { timezone: "UTC", baseCurrency: "EUR" };
  mocks.annualReturns = undefined;
  const view = renderNewPage();
  fireEvent.click(screen.getByText("Project", { exact: true }));
  expect(screen.getByLabelText("Assumed annual return")).toHaveValue("");
  expect(screen.getByRole("button", { name: "Create Goal" })).toBeDisabled();

  mocks.annualReturns = { ...BACKEND_RETURNS, project: 0.025 };
  view.rerender(
    <MemoryRouter>
      <FormattingProvider locale="en-US">
        <GoalNewPage />
      </FormattingProvider>
    </MemoryRouter>,
  );
  expect(screen.getByLabelText("Assumed annual return")).toHaveValue("2.5");
});

it("offers the French goal types in order, the generic save-up last", () => {
  renderNewPage();
  const titles = [
    "Emergency fund",
    "Home down payment",
    "Children's education",
    "Project",
    "Retirement",
    "Savings Goal",
  ].map((title) => screen.getByText(title, { exact: true }));
  for (let i = 1; i < titles.length; i++) {
    expect(titles[i - 1].compareDocumentPosition(titles[i])).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
  }
});

it("reseeds the retirement birth month when selected after settings load", () => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-01-01T01:00:00Z"));
  const content = () => (
    <MemoryRouter>
      <FormattingProvider locale="en-US">
        <GoalNewPage />
      </FormattingProvider>
    </MemoryRouter>
  );
  const { rerender } = render(content());
  mocks.settings = { timezone: "America/Los_Angeles", baseCurrency: "USD" };
  rerender(content());

  fireEvent.click(screen.getByText("Retirement", { exact: true }));
  expect(screen.getByLabelText("Birth month")).toHaveValue("1995-12");
  expect(screen.getByText("Current age is 30.")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Create Goal" }));
  const input = mocks.mutate.mock.calls[0][0] as { initialPlan: { settingsJson: string } };
  const plan = JSON.parse(input.initialPlan.settingsJson) as RetirementPlan;
  expect(plan.personal).toMatchObject({
    birthYearMonth: "1995-12",
    currentAge: 30,
  });
});

it("opens the new goal when its save ends while the screen is out of sight", async () => {
  // On a phone, a screen left for another tab is a hidden <Activity>.
  let finish: (result: { goal: { id: string }; plan: null }) => void = () => undefined;
  const saved = new Promise<{ goal: { id: string }; plan: null }>((resolve) => (finish = resolve));
  mocks.useCreateGoalFlow = () => useMutation({ mutationFn: () => saved });
  mocks.settings = { timezone: "UTC", baseCurrency: "USD" };
  const client = new QueryClient();
  const content = (hidden: boolean) => (
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={["/goals/new"]}>
        <FormattingProvider locale="en-US">
          <Routes>
            <Route
              path="/goals/new"
              element={
                <Activity mode={hidden ? "hidden" : "visible"}>
                  <GoalNewPage />
                </Activity>
              }
            />
            <Route path="/goals/:id" element={<p>Goal page</p>} />
          </Routes>
        </FormattingProvider>
      </MemoryRouter>
    </QueryClientProvider>
  );
  const saveStatus = () => client.getMutationCache().getAll()[0]?.state.status;
  const { rerender } = render(content(false));
  fireEvent.click(screen.getByText("Retirement", { exact: true }));
  fireEvent.click(screen.getByRole("button", { name: "Create Goal" }));
  await waitFor(() => expect(saveStatus()).toBe("pending"));

  rerender(content(true));
  act(() => finish({ goal: { id: "goal-1" }, plan: null }));
  await waitFor(() => expect(saveStatus()).toBe("success"));
  expect(screen.queryByText("Goal page")).not.toBeInTheDocument();

  rerender(content(false));
  await waitFor(() => expect(screen.getByText("Goal page")).toBeInTheDocument());
});
