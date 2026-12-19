import { render, screen, within } from "@testing-library/react";
import { FormattingProvider } from "@wealthfolio/ui";
import i18n from "i18next";
import { MemoryRouter } from "react-router-dom";
import { afterEach, describe, expect, it, vi } from "vitest";

import frGoals from "@/i18n/locales/fr/goals.json";
import type { Goal } from "@/lib/types";
import { GoalCard } from "../components/goal-card";
import { GoalInsightPanel } from "./goal-insight-panel";
import {
  nextStepText,
  requiredReturnText,
  statusReasonText,
  type InsightFormatters,
} from "./insight-text";
import type { GoalInsight } from "./types";
import { useInsightFormatters } from "./use-insight-formatters";

const privacy = vi.hoisted(() => ({ hidden: false }));

vi.mock("@/hooks/use-balance-privacy", () => ({
  useBalancePrivacy: () => ({ isBalanceHidden: privacy.hidden }),
}));

vi.mock("@/lib/settings-provider", () => ({
  useSettingsContext: () => ({
    settings: { baseCurrency: "EUR", timezone: "Europe/Paris" },
  }),
}));

afterEach(async () => {
  privacy.hidden = false;
  await i18n.changeLanguage("en");
});

const t = i18n.t.bind(i18n) as (key: string, options?: Record<string, unknown>) => string;

const fmt: InsightFormatters = {
  amount: (value) => `€${Math.round(value)}`,
  percent: (value, digits = 1) => `${(value * 100).toFixed(digits)}%`,
  number: (value) => String(value),
  month: (iso) => iso.slice(0, 7),
};

function insight(overrides: Partial<GoalInsight> = {}): GoalInsight {
  return {
    goalId: "goal-1",
    goalType: "home",
    status: "compromised",
    statusReason: "projected_share",
    projectedRatio: 0.92,
    successProbability: null,
    planningHorizonAge: null,
    currentValue: 12000,
    targetAmount: 40000,
    targetDate: "2030-06-30",
    projectedCompletionDate: "2031-02-28",
    monthlyContribution: 400,
    assumedAnnualReturn: 0.03,
    requiredReturn: { kind: "rate", annualRate: 0.061 },
    requiredMonthlyContribution: 465.4,
    reserveMonths: null,
    nextStep: "raise_monthly",
    ...overrides,
  };
}

describe("insight texts", () => {
  it("asks for a target date before judging the pace, and offers no rate on a negative value", () => {
    const undated = insight({
      status: "undetermined",
      statusReason: "no_target_date",
      targetDate: null,
    });
    expect(statusReasonText(t, undated, fmt)).toBe(
      "At this pace, the goal would be reached in 2031-02; add a target date to judge the pace.",
    );
    expect(statusReasonText(t, { ...undated, projectedCompletionDate: null }, fmt)).toBe(
      "Without a target date the pace can't be judged: add a target date.",
    );
    expect(requiredReturnText(t, { kind: "negative_value", annualRate: null }, fmt)).toEqual({
      text: "Not computable: the current value is negative",
      tone: "muted",
    });
    expect(
      statusReasonText(t, insight({ status: "undetermined", statusReason: "plan_to_fix" }), fmt),
    ).toBe("This goal's plan holds an invalid value: it needs correcting.");
  });

  it("explains the status by the share projected at the target date", () => {
    expect(statusReasonText(t, insight(), fmt)).toBe(
      "At this pace, you reach 92% of the goal by the target date.",
    );
    expect(
      statusReasonText(
        t,
        insight({
          goalType: "retirement",
          statusReason: "success_probability",
          successProbability: 0.81,
          planningHorizonAge: 95,
        }),
        fmt,
      ),
    ).toBe("In 81% of simulated markets, the plan lasts to age 95.");
  });

  it("words every kind of required return", () => {
    const text = (kind: GoalInsight["requiredReturn"]["kind"], annualRate: number | null = null) =>
      requiredReturnText(t, { kind, annualRate }, fmt);
    expect(text("rate", 0.061)).toEqual({ text: "6.1% a year", tone: "neutral" });
    expect(text("contributions_suffice", -0.042).text).toBe(
      "None: contributions are enough, even at -4.2% a year",
    );
    expect(text("contributions_suffice").text).toBe("None: contributions are enough");
    expect(text("impossible")).toEqual({
      text: "Out of reach without more contributions",
      tone: "negative",
    });
    expect(text("already_reached").text).toBe("Already reached");
    expect(text("past_date").text).toBe("Target date passed");
    expect(text("no_target_date").text).toBe("Needs a target date");
    expect(text("not_applicable").text).toBe("—");
  });

  it("states the next step as information, with the extra monthly amount", () => {
    expect(nextStepText(t, insight(), fmt)).toBe(
      "With €465 a month (€65 more than planned), the goal is reached by the target date. " +
        "At the current pace, it would be in 2031-02.",
    );
    expect(
      nextStepText(
        t,
        insight({ status: "ahead", nextStep: "keep_pace", projectedCompletionDate: "2029-01-31" }),
        fmt,
      ),
    ).toBe("At the current pace, the goal is reached in 2029-01, ahead of the target date.");
    expect(nextStepText(t, insight({ nextStep: "none" }), fmt)).toBeNull();
  });

  it("never phrases a step as advice", async () => {
    i18n.addResourceBundle("fr", "goals", frGoals, true, true);
    await i18n.changeLanguage("fr");
    const steps: GoalInsight["nextStep"][] = [
      "mark_achieved",
      "link_accounts",
      "set_target_amount",
      "set_target_date",
      "past_due",
      "raise_monthly",
      "keep_pace",
      "open_retirement_plan",
      "check_valuations",
    ];
    for (const nextStep of steps) {
      const text = nextStepText(t, insight({ nextStep }), fmt) ?? "";
      expect(text).not.toMatch(/devriez|devrais|conseill|recommand|il faut/i);
    }
    expect(statusReasonText(t, insight(), fmt)).toBe(
      "À ce rythme, vous atteignez 92% de l'objectif à la date prévue.",
    );
  });
});

const goal: Goal = {
  id: "goal-1",
  goalType: "home",
  title: "Flat",
  statusLifecycle: "active",
  statusHealth: "at_risk",
  priority: 1,
  summaryCurrentValue: 12000,
  summaryTargetAmount: 40000,
  summaryProgress: 0.3,
  targetDate: "2030-06-30",
  createdAt: "2026-08-18T00:00:00Z",
  updatedAt: "2026-08-18T00:00:00Z",
};

function renderCard(item: GoalInsight) {
  return render(
    <MemoryRouter>
      <FormattingProvider locale="en-US">
        <GoalCard goal={goal} insight={item} />
      </FormattingProvider>
    </MemoryRouter>,
  );
}

describe("GoalCard with its insight", () => {
  it("shows the type, the status chip, the required return and the next step", () => {
    renderCard(insight());
    expect(screen.getByText("Home down payment")).toBeInTheDocument();
    expect(screen.getByText("Off track")).toBeInTheDocument();
    expect(screen.getByTestId("goal-insight-required-return")).toHaveTextContent("6.1% a year");
    expect(screen.getByText(/With €465 a month \(€65 more than planned\)/)).toBeInTheDocument();
  });

  it("reads the status from the insight rather than the stored health", () => {
    renderCard(insight({ status: "ahead", nextStep: "keep_pace" }));
    expect(screen.getByText("Ahead")).toBeInTheDocument();
    expect(screen.queryByText("At risk")).not.toBeInTheDocument();
  });

  it("masks the amounts of its sentences while balances are hidden", () => {
    privacy.hidden = true;
    renderCard(insight());
    expect(screen.getByText(/With •••• a month \(•••• more than planned\)/)).toBeInTheDocument();
    expect(screen.queryByText(/€465/)).not.toBeInTheDocument();
  });
});

function Panel({ item }: { item: GoalInsight }) {
  const formatters = useInsightFormatters("EUR");
  return (
    <GoalInsightPanel
      insight={item}
      typeLabel="Emergency fund"
      formatters={formatters}
      monthlySpending={{
        averageMonthlySpending: 1850.5,
        averageFrom: "2025-01",
        averageTo: "2025-12",
        currency: "EUR",
      }}
    />
  );
}

describe("GoalInsightPanel", () => {
  it("shows an emergency fund's spending basis, its required return and monthly contribution", () => {
    render(
      <FormattingProvider locale="en-US">
        <Panel
          item={insight({
            goalType: "emergency_fund",
            reserveMonths: 6,
            status: "on_track",
            projectedRatio: 1.04,
            requiredReturn: { kind: "contributions_suffice", annualRate: -0.03 },
            requiredMonthlyContribution: 350,
            nextStep: "keep_pace",
            projectedCompletionDate: "2030-04-30",
          })}
        />
      </FormattingProvider>,
    );
    const panel = screen.getByTestId("goal-insight-panel");
    expect(within(panel).getByText("On track")).toBeInTheDocument();
    expect(
      within(panel).getByText(
        "Target: 6 months × €1,851 average monthly spending (January 2025 – December 2025, as in the Treasury tab).",
      ),
    ).toBeInTheDocument();
    expect(within(panel).getByTestId("goal-insight-required-return")).toHaveTextContent(
      "None: contributions are enough, even at -3.0% a year",
    );
    expect(within(panel).getByText("€350/month")).toBeInTheDocument();
    expect(within(panel).getByText("Planned: €400/month")).toBeInTheDocument();
    expect(within(panel).getByText("104%")).toBeInTheDocument();
  });

  it("shows a retirement goal's probability of success", () => {
    render(
      <FormattingProvider locale="en-US">
        <Panel
          item={insight({
            goalType: "retirement",
            status: "on_track",
            statusReason: "success_probability",
            successProbability: 0.78,
            planningHorizonAge: 95,
            nextStep: "open_retirement_plan",
          })}
        />
      </FormattingProvider>,
    );
    expect(screen.getByText("78%")).toBeInTheDocument();
    expect(screen.getByText("Probability of success")).toBeInTheDocument();
    expect(
      screen.getByText("The scenarios and levers are in the retirement plan below."),
    ).toBeInTheDocument();
  });
});
