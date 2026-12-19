import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import enGoals from "@/i18n/locales/en/goals.json";
import type { Goal, SaveUpOverviewDTO } from "@/lib/types";
import { fireEvent, render, screen, waitFor } from "@/test/render";
import SaveUpDetailPage from "./save-up-detail";

const mocks = vi.hoisted(() => ({
  saveGoalPlan: vi.fn(),
  updateGoal: vi.fn(),
  previewSaveUpOverview: vi.fn(),
  success: vi.fn(),
  error: vi.fn(),
}));

vi.mock("@/adapters", () => ({
  saveGoalPlan: mocks.saveGoalPlan,
  updateGoal: mocks.updateGoal,
  previewSaveUpOverview: mocks.previewSaveUpOverview,
}));
vi.mock("sonner", () => ({ toast: { success: mocks.success, error: mocks.error } }));
vi.mock("@/hooks/use-balance-privacy", () => ({
  useBalancePrivacy: () => ({ isBalanceHidden: false }),
}));
vi.mock("@/lib/settings-provider", () => ({
  useSettingsContext: () => ({ settings: { baseCurrency: "USD" } }),
}));
vi.mock("../../components/goal-funding-editor", () => ({ GoalFundingEditor: () => null }));
vi.mock("./save-up-projection-card", () => ({ SaveUpProjectionCard: () => null }));

const goal: Goal = {
  id: "goal-1",
  goalType: "home",
  title: "Home",
  statusLifecycle: "active",
  statusHealth: "on_track",
  priority: 1,
  targetAmount: 10000,
  summaryCurrentValue: 1000,
  createdAt: "2026-08-18T00:00:00Z",
  updatedAt: "2026-08-18T00:00:00Z",
};

const preview: SaveUpOverviewDTO = {
  currentValue: 1000,
  targetAmount: 20000,
  progress: 0.05,
  health: "at_risk",
  status: "compromised",
  projectedRatio: 0.95,
  requiredAnnualReturn: { kind: "rate", annualRate: 0.07 },
  expectedAnnualReturn: 0.03,
  projectedValueAtTargetDate: 19000,
  requiredMonthlyContribution: 500,
  projectedCompletionDate: null,
  trajectory: [],
};

let queryClient: QueryClient;

function wrapper({ children }: { children: ReactNode }) {
  return <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>;
}

async function savePlan(succeeds = true) {
  const view = render(<SaveUpDetailPage goal={goal} plan={null} defaultAnnualReturn={0.03} />, {
    wrapper,
  });
  fireEvent.click(screen.getByRole("button", { name: "Edit Savings Inputs" }));
  fireEvent.change(screen.getAllByRole("slider")[0], { target: { value: "20000" } });
  // The header and footer both render Save; it reads "Previewing…" until the preview resolves.
  const [save] = await screen.findAllByRole("button", { name: "Save" });
  await waitFor(() => expect(save).toBeEnabled());
  fireEvent.click(save);
  await waitFor(() => {
    expect(mocks.saveGoalPlan).toHaveBeenCalledTimes(succeeds ? 1 : 0);
    expect(mocks.updateGoal).toHaveBeenCalledTimes(1);
    expect(queryClient.isMutating()).toBe(0);
  });
  return view;
}

beforeEach(() => {
  vi.clearAllMocks();
  queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  mocks.previewSaveUpOverview.mockResolvedValue(preview);
  mocks.saveGoalPlan.mockResolvedValue({});
});

describe("SaveUpDetailPage plan save", () => {
  it("saves inputs in order and leaves calculated fields to the backend", async () => {
    mocks.updateGoal.mockResolvedValue(goal);

    await savePlan();

    expect(mocks.updateGoal).toHaveBeenCalledWith(
      expect.objectContaining({
        targetAmount: 20000,
        targetDate: null,
        statusHealth: "on_track",
      }),
    );
    expect(mocks.updateGoal.mock.invocationCallOrder[0]).toBeLessThan(
      mocks.saveGoalPlan.mock.invocationCallOrder[0],
    );
    expect(mocks.updateGoal.mock.calls[0][0]).not.toHaveProperty("projectedValueAtTargetDate");
    expect(mocks.success.mock.calls).toEqual([[enGoals.plan_saved]]);
    expect(mocks.error).not.toHaveBeenCalled();
  });

  it("keeps the draft open and does not save the plan when target persistence fails", async () => {
    mocks.updateGoal.mockRejectedValue(new Error("locked"));

    await savePlan(false);
    expect(mocks.success).not.toHaveBeenCalled();
    expect(mocks.error.mock.calls).toEqual([[enGoals.goal_error]]);
    expect(screen.getAllByRole("button", { name: "Save" })[0]).toBeEnabled();
  });
  it("keeps the draft after a partial save when the plan write fails", async () => {
    mocks.updateGoal.mockResolvedValue(goal);
    mocks.saveGoalPlan.mockRejectedValue(new Error("locked"));
    const view = await savePlan();
    view.rerender(
      <SaveUpDetailPage
        goal={{ ...goal, targetAmount: 20000 }}
        plan={null}
        defaultAnnualReturn={0.03}
      />,
    );
    expect(mocks.success).not.toHaveBeenCalled();
    expect(mocks.error).toHaveBeenCalledWith(enGoals.plan_error);
    expect(screen.getAllByRole("button", { name: "Save" })[0]).toBeEnabled();
  });
});

describe("SaveUpDetailPage dates", () => {
  const lateGoal = { ...goal, targetAmount: 20000, targetDate: "2026-12-30" };

  it("shows the day for the target date and finish when they fall in the same month", () => {
    render(
      <SaveUpDetailPage
        goal={lateGoal}
        plan={null}
        overview={{ ...preview, projectedCompletionDate: "2026-12-31" }}
      />,
      { wrapper },
    );

    expect(screen.getByRole("heading", { level: 2 })).toHaveTextContent("by Dec 30, 2026.");
    // The hero metric and the plan sidebar.
    expect(screen.getAllByText("Dec 30, 2026")).toHaveLength(2);
    expect(screen.getByText("Dec 31, 2026")).toBeInTheDocument();
    expect(screen.queryByText("Dec 2026")).not.toBeInTheDocument();
  });

  it("shows only the month when the finish falls in another month", () => {
    render(
      <SaveUpDetailPage
        goal={lateGoal}
        plan={null}
        overview={{ ...preview, projectedCompletionDate: "2027-01-04" }}
      />,
      { wrapper },
    );

    expect(screen.getAllByText("Dec 2026")).toHaveLength(2);
    expect(screen.getByText("Jan 2027")).toBeInTheDocument();
    expect(screen.queryByText("Dec 30, 2026")).not.toBeInTheDocument();
  });
});

describe("SaveUpDetailPage assumed return", () => {
  it("saves the return the backend computed with, not another default", async () => {
    mocks.updateGoal.mockResolvedValue(goal);
    render(
      <SaveUpDetailPage
        goal={goal}
        plan={null}
        overview={{ ...preview, expectedAnnualReturn: 0.035 }}
        defaultAnnualReturn={0.03}
      />,
      { wrapper },
    );
    fireEvent.click(screen.getByRole("button", { name: "Edit Savings Inputs" }));
    fireEvent.change(screen.getAllByRole("slider")[0], { target: { value: "20000" } });
    const [save] = await screen.findAllByRole("button", { name: "Save" });
    await waitFor(() => expect(save).toBeEnabled());
    fireEvent.click(save);
    await waitFor(() => expect(mocks.saveGoalPlan).toHaveBeenCalledTimes(1));
    const saved = mocks.saveGoalPlan.mock.calls[0][0] as { settingsJson: string };
    const settings = JSON.parse(saved.settingsJson) as { expectedAnnualReturn: number };
    expect(settings.expectedAnnualReturn).toBe(0.035);
  });

  it("waits for the assumed return before editing", () => {
    render(<SaveUpDetailPage goal={goal} plan={null} />, { wrapper });
    expect(screen.getByRole("button", { name: "Edit Savings Inputs" })).toBeDisabled();
  });
});

describe("SaveUpDetailPage status", () => {
  it("leaves the status chip to the goal panel: shown once on the page", () => {
    render(<SaveUpDetailPage goal={goal} plan={null} overview={preview} />, { wrapper });
    expect(screen.queryByText(enGoals.insight.status.compromised)).not.toBeInTheDocument();
    expect(screen.getByText(enGoals.save_up.savings_plan)).toBeInTheDocument();
  });
});
