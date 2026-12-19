import { describe, expect, it } from "vitest";

import type {
  TreasuryAccount,
  TreasuryCounterpart,
  TreasuryForecast,
  TreasuryTransfer,
} from "../types";
import { forecastAlerts, forecastPoints } from "./forecast";
import { accountColors, everydayBalances, levelTotals, orderAccounts } from "./levels";
import { monthLowPoints, typicalMonth } from "./low-points";
import { transferMonths, transferPairs } from "./transfers";

function account(id: string, level: TreasuryAccount["level"], balances: number[]): TreasuryAccount {
  return {
    id,
    name: id,
    accountType: level === "card" ? "CREDIT_CARD" : "CASH",
    currency: "EUR",
    level,
    levelIsSet: false,
    balances,
    closingBalance: balances.at(-1) ?? 0,
  };
}

describe("levels", () => {
  const accounts = [
    account("passbook", "savings", [500, 500]),
    account("card", "card", [-50, -80]),
    account("current", "immediate", [100, 300]),
    account("passbook-2", "savings", [900, 900]),
  ];

  it("orders the accounts by level, the largest first within one", () => {
    expect(orderAccounts(accounts).map((a) => a.id)).toEqual([
      "current",
      "passbook-2",
      "passbook",
      "card",
    ]);
  });

  it("shades the accounts of a level from its full colour", () => {
    const colors = accountColors(accounts);
    expect(colors["passbook-2"]).toBe("#6B8E54");
    expect(colors.passbook).toContain("45%");
    expect(colors.current).toBe("var(--spending-deep)");
  });

  it("totals each level, and counts the cards against the everyday money", () => {
    expect(levelTotals(accounts)).toEqual({ immediate: 300, savings: 1400, locked: 0, card: -80 });
    expect(everydayBalances(accounts, 2)).toEqual([50, 220]);
    // Without an everyday account, every account counts.
    expect(everydayBalances([accounts[0], accounts[3]], 2)).toEqual([1400, 1400]);
  });
});

describe("low points", () => {
  const dates = ["2026-01-30", "2026-01-31", "2026-02-01", "2026-02-02", "2026-02-03"];
  const balances = [400, 300, -20, 150, 2000];

  it("finds each month's lowest day and its days under zero and the threshold", () => {
    expect(monthLowPoints(dates, balances, 200)).toEqual([
      {
        month: "2026-01",
        lowest: 300,
        lowestDate: "2026-01-31",
        daysBelowZero: 0,
        daysBelowThreshold: 0,
        days: 2,
      },
      {
        month: "2026-02",
        lowest: -20,
        lowestDate: "2026-02-01",
        daysBelowZero: 1,
        daysBelowThreshold: 2,
        days: 3,
      },
    ]);
    expect(monthLowPoints(dates, balances, null)[1].daysBelowThreshold).toBe(0);
  });

  it("averages each day of the month against the end of the month before", () => {
    const days = [
      "2026-01-31",
      "2026-02-01",
      "2026-02-02",
      "2026-02-28",
      "2026-03-01",
      "2026-03-02",
    ];
    const values = [1000, 900, 2900, 1100, 1000, 3100];
    const profile = typicalMonth(days, values);
    // January has no first day in the data: only February and March count.
    expect(profile.months).toBe(2);
    expect(profile.points.find((p) => p.day === 1)).toEqual({
      day: 1,
      average: -100,
      low: -100,
      high: -100,
      months: 2,
    });
    // Day 2: +1900 in February, +2000 in March; the middle half between their quartiles.
    expect(profile.points.find((p) => p.day === 2)).toEqual({
      day: 2,
      average: 1950,
      low: 1925,
      high: 1975,
      months: 2,
    });
    expect(profile.deepestDay).toBe(1);
    expect(profile.highestDay).toBe(2);
  });
});

describe("transfers", () => {
  const accounts: TreasuryCounterpart[] = [
    { id: "current", name: "Current", accountType: "CASH", level: "immediate", retained: true },
    { id: "passbook", name: "Passbook", accountType: "CASH", level: "savings", retained: true },
    { id: "plan", name: "Plan", accountType: "CASH", level: "locked", retained: false },
    { id: "pea", name: "PEA", accountType: "SECURITIES", level: null, retained: false },
  ];
  const transfer = (month: string, from: string, to: string, amount: number): TreasuryTransfer => ({
    month,
    fromAccountId: from,
    toAccountId: to,
    amount,
    count: 1,
  });
  const transfers = [
    transfer("2026-01", "current", "passbook", 300),
    transfer("2026-01", "current", "pea", 200),
    transfer("2026-01", "current", "plan", 45),
    transfer("2026-02", "passbook", "current", 100),
    transfer("2026-02", "passbook", "pea", 500),
    transfer("2026-02", "current", "passbook", 50),
  ];

  it("splits each month's moves out of and back into the everyday accounts", () => {
    expect(transferMonths(transfers, accounts, ["2026-01", "2026-02", "2026-03"])).toEqual([
      { month: "2026-01", toSavings: 300, toLocked: 45, toInvestments: 200, back: 0 },
      // Passbook to PEA stays out: neither side is everyday money.
      { month: "2026-02", toSavings: 50, toLocked: 0, toInvestments: 0, back: -100 },
      { month: "2026-03", toSavings: 0, toLocked: 0, toInvestments: 0, back: 0 },
    ]);
  });

  it("sums each pair of accounts over the period, the largest first", () => {
    expect(transferPairs(transfers).slice(0, 2)).toEqual([
      { fromAccountId: "passbook", toAccountId: "pea", amount: 500, count: 1 },
      { fromAccountId: "current", toAccountId: "passbook", amount: 350, count: 2 },
    ]);
  });
});

describe("forecast", () => {
  const accounts = [
    account("current", "immediate", [400]),
    account("card", "card", [-100]),
    account("passbook", "savings", [5000]),
  ];
  const forecast = (
    belowZero: Record<string, string | null>,
    possiblyBelowZero: string | null,
  ): TreasuryForecast => ({
    startDate: "2026-12-01",
    dates: ["2026-12-01", "2026-12-02", "2026-12-03"],
    everyday: {
      accountIds: ["current", "card"],
      expected: [300, 250, 200],
      low: [300, 150, 50],
      high: [300, 350, 400],
      ranged: true,
      possiblyBelowZero,
    },
    accounts: Object.entries(belowZero).map(([accountId, firstBelowZero]) => ({
      accountId,
      expected: [0, 0, 0],
      firstBelowZero,
    })),
    recurrences: [],
    operations: [],
  });

  it("reads the everyday path over the chosen horizon", () => {
    expect(forecastPoints(forecast({}, null), 1)).toEqual([
      { date: "2026-12-01", expected: 300, low: 300, high: 300 },
      { date: "2026-12-02", expected: 250, low: 150, high: 350 },
    ]);
  });

  it("warns about the accounts expected under zero, soonest first, never a card", () => {
    const alerts = forecastAlerts(
      forecast({ passbook: "2026-12-03", current: "2026-12-02", card: "2026-12-02" }, "2026-12-02"),
      accounts,
    );
    // The everyday money's low end adds nothing when an account already warns.
    expect(alerts).toEqual([
      { accountId: "current", name: "current", date: "2026-12-02", expected: true },
      { accountId: "passbook", name: "passbook", date: "2026-12-03", expected: true },
    ]);
  });

  it("falls back on the everyday money's low end when no account is expected under zero", () => {
    expect(forecastAlerts(forecast({ current: null }, "2026-12-03"), accounts)).toEqual([
      { accountId: null, name: null, date: "2026-12-03", expected: false },
    ]);
    expect(forecastAlerts(forecast({ current: null }, null), accounts)).toEqual([]);
  });
});
