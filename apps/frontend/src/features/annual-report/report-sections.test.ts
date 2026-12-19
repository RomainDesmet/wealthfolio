import { describe, expect, it } from "vitest";

import {
  fiscalOverview,
  lifeInsurance,
  pea,
  per,
} from "@/features/envelopes/fiscal-fixtures.test-data";
import type { DebtRatio } from "@/features/financial-profile/types";
import type { CategoryMeta } from "@/features/spending/lib/category-rollup";
import type { MonthlyReport } from "@/features/spending/types/report";
import type { TreasuryReport } from "@/features/treasury/types";
import { performanceSummaryScopeKey } from "@/adapters";
import type {
  Account,
  Goal,
  IncomeSummary,
  LookThroughExposure,
  NetWorthHistoryPoint,
  NetWorthResponse,
  PassiveIncomeForecast,
  PerformanceResult,
} from "@/lib/types";

import {
  buildDebtSection,
  buildEnvelopesSection,
  buildExposureSection,
  buildGoalsSection,
  buildIncomeSection,
  buildNetWorthSection,
  buildPerformanceSection,
  buildSpendingSection,
  buildTreasurySection,
  TOP_SPENDING_CATEGORIES,
} from "./report-sections";
import { reportPeriod } from "./report-year";

const PAST = reportPeriod(2025, "2026-12-19");
const CURRENT = reportPeriod(2026, "2026-12-19");

function point(
  date: string,
  netWorth: number,
  extra: Partial<NetWorthHistoryPoint> = {},
): NetWorthHistoryPoint {
  return {
    date,
    portfolioValue: netWorth,
    alternativeAssetsValue: 0,
    totalLiabilities: 0,
    totalAssets: netWorth,
    netWorth,
    netContribution: 0,
    breakdown: { investments: netWorth },
    currency: "EUR",
    valueStatus: "complete",
    ...extra,
  };
}

describe("net worth section", () => {
  const snapshot = {
    assets: { total: 0, breakdown: [{ category: "investments", name: "Investments", value: 0 }] },
  } as unknown as NetWorthResponse;
  const build = (history: NetWorthHistoryPoint[] | undefined) =>
    buildNetWorthSection({
      history,
      endSnapshot: snapshot,
      currency: "EUR",
      categoryLabel: (_, name) => name,
    });

  it("is skipped without history, or without two well-valued days", () => {
    expect(build(undefined)).toBeNull();
    expect(build([point("2025-01-01", 100)])).toBeNull();
    expect(
      build([
        point("2025-01-01", 100),
        point("2025-12-31", 120, { valueStatus: "partialUnpriced" }),
      ]),
    ).toBeNull();
  });

  it("keeps the year when one day is badly valued, leaves that day out and says so", () => {
    const section = build([
      point("2024-12-31", 1000),
      point("2025-06-30", 0, {
        valueStatus: "partialUnpriced",
        missingFx: [{ itemId: "a", fromCurrency: "USD", toCurrency: "EUR" }],
      }),
      point("2025-12-31", 1300),
    ])!;
    expect(section).not.toBeNull();
    expect(section.incompleteDays).toBe(1);
    expect(section.missingFx).toEqual(["USD → EUR"]);
    expect(section.curve.map((p) => p.value)).toEqual([1000, 1300]);
    expect(section.change.amount).toBe(300);
  });

  it("lists every asset category held at the opening or the close, so each column adds up", () => {
    const section = buildNetWorthSection({
      history: [
        point("2024-12-31", 1000, { breakdown: { cash: 100, properties: 900 } }),
        point("2025-12-31", 1200, { breakdown: { cash: 1200, "loan-1": 300 } }),
      ],
      endSnapshot: {
        assets: { total: 1200, breakdown: [{ category: "cash", name: "Cash", value: 1200 }] },
      } as unknown as NetWorthResponse,
      currency: "EUR",
      categoryLabel: (_, name) => name,
    })!;
    // Le bien vendu dans l'année garde sa ligne ; l'emprunt n'est pas une catégorie d'actifs.
    expect(section.categories.map((row) => [row.key, row.start, row.end])).toEqual([
      ["cash", 100, 1200],
      ["properties", 900, 0],
    ]);
    expect(section.categories.reduce((sum, row) => sum + row.start, 0)).toBe(section.start.value);
  });

  it("keeps the first point and the last point of each month, and the year's change", () => {
    const section = build([
      point("2025-01-01", 1000),
      point("2025-01-15", 1050),
      point("2025-01-31", 1100),
      point("2025-02-10", 1080),
      point("2025-02-28", 1200),
    ])!;
    expect(section.curve.map((p) => p.date)).toEqual(["2025-01-01", "2025-01-31", "2025-02-28"]);
    expect(section.change.amount).toBe(200);
    expect(section.change.percent).toBeCloseTo(0.2);
    expect(section.showPercent).toBe(true);
    expect(section.categories).toEqual([
      expect.objectContaining({ key: "investments", start: 1000, end: 1200 }),
    ]);
  });

  it("shows no percentage from a negative net worth", () => {
    const section = build([point("2025-01-01", -500), point("2025-12-31", 300)])!;
    expect(section.showPercent).toBe(false);
  });
});

function returns(
  twr: number | null,
  moneyWeighted: number | null,
  returnOnCost: number | null = null,
): PerformanceResult["returns"] {
  return {
    twr: { period: twr },
    moneyWeighted: { period: moneyWeighted },
    returnOnCost: { period: returnOnCost },
  };
}

function performance(overrides: Partial<PerformanceResult>): PerformanceResult {
  return {
    scope: { id: "portfolio:all", currency: "EUR" },
    period: { startDate: "2025-01-01", endDate: "2025-12-31" },
    returns: returns(0.08, 0.07),
    risk: { volatility: 0.12, maxDrawdown: -0.09 },
    dataQuality: { status: "ok" },
    summary: {
      amount: 4200,
      basis: "marketValue",
      quality: "ok",
      amountStatus: "complete",
      basisStatus: "complete",
      reasons: [],
    },
    series: [],
    ...overrides,
  } as PerformanceResult;
}

describe("performance section", () => {
  const accounts = [
    { id: "a", name: "Broker" },
    { id: "b", name: "Savings" },
    { id: "c", name: "Empty" },
    { id: "d", name: "Idle" },
  ] as Account[];

  it("is skipped without a portfolio result or without data", () => {
    const base = { perAccount: undefined, accounts, currency: "EUR", totalLabel: "All" };
    expect(buildPerformanceSection({ ...base, total: undefined })).toBeNull();
    expect(
      buildPerformanceSection({
        ...base,
        total: performance({ dataQuality: { status: "noData" } }),
      }),
    ).toBeNull();
  });

  it("reads TWR, MWR and the gain, and lists the accounts that have figures", () => {
    const section = buildPerformanceSection({
      total: performance({}),
      perAccount: {
        [performanceSummaryScopeKey(["a"])]: performance({
          summary: { ...performance({}).summary!, amount: 3000 },
        }),
        [performanceSummaryScopeKey(["b"])]: performance({
          // Suivi par positions : ni TWR ni MWR, le rendement sur le coût en tient lieu.
          returns: returns(null, null, 0.03),
          summary: { ...performance({}).summary!, amount: 120 },
        }),
        [performanceSummaryScopeKey(["c"])]: performance({ dataQuality: { status: "noData" } }),
        // Un compte qui n'a rien rapporté ni perdu sur l'année n'apparaît pas.
        [performanceSummaryScopeKey(["d"])]: performance({
          returns: returns(0, 0),
          summary: { ...performance({}).summary!, amount: 0 },
        }),
      },
      accounts,
      currency: "EUR",
      totalLabel: "All",
    })!;
    expect(section.total).toMatchObject({
      twr: 0.08,
      twrIsRoi: false,
      mwr: 0.07,
      gain: 4200,
      volatility: 0.12,
    });
    expect(section.accounts.map((row) => row.name)).toEqual(["Broker", "Savings"]);
    // Un compte suivi par positions : le rendement sur le coût, pas de MWR.
    expect(section.accounts[1]).toMatchObject({ twr: 0.03, twrIsRoi: true, mwr: null, gain: 120 });
    expect(section.accounts[0].twrIsRoi).toBe(false);
  });
});

describe("spending section", () => {
  const meta = new Map<string, CategoryMeta>(
    Array.from({ length: 9 }, (_, i) => [
      `c${i}`,
      { name: `Category ${i}`, color: null, icon: null, parentId: null },
    ]),
  );
  const report = (overrides: Partial<MonthlyReport["current"]> = {}): MonthlyReport => ({
    baseCurrency: "EUR",
    current: {
      income: 3000,
      outflow: 2000,
      saved: 300,
      fromSavings: 100,
      net: 800,
      count: 10,
      ...overrides,
    },
    prior: { income: 0, outflow: 0, saved: 0, net: 0, count: 0 },
    spendingBreakdown: Array.from({ length: 9 }, (_, i) => ({
      taxonomyId: "spending_categories",
      categoryId: `c${i}`,
      amount: 100 * (9 - i),
      count: 1,
    })),
    incomeBreakdown: [],
    savingsBreakdown: [],
    byDay: [
      { date: "2025-01-05", income: 1000, outflow: 400 },
      { date: "2025-01-20", income: 500, outflow: 100 },
      { date: "2025-03-02", income: 0, outflow: 50 },
      { date: "2024-12-31", income: 999, outflow: 999 },
    ],
    byDayByCategory: [],
  });

  it("is skipped without a report or with an empty year", () => {
    const base = { categoriesMeta: meta, uncategorizedLabel: "Other", year: 2025 };
    expect(buildSpendingSection({ ...base, report: undefined })).toBeNull();
    expect(buildSpendingSection({ ...base, report: report({ income: 0, outflow: 0 }) })).toBeNull();
  });

  it("keeps the main categories, sums the rest and the months, and the savings rate", () => {
    const section = buildSpendingSection({
      report: report(),
      categoriesMeta: meta,
      uncategorizedLabel: "Other",
      year: 2025,
    })!;
    expect(section.categories).toHaveLength(TOP_SPENDING_CATEGORIES);
    expect(section.categories[0]).toMatchObject({ id: "c0", amount: 900, share: 900 / 4500 });
    expect(section.other).toBe(200 + 100);
    expect(section.savingsRate).toBeCloseTo((3000 - 2000) / 3000);
    expect(section.saved).toBe(200);
    expect(section.months).toHaveLength(12);
    expect(section.months[0]).toEqual({ month: "2025-01", spent: 500, income: 1500 });
    expect(section.months[2]).toEqual({ month: "2025-03", spent: 50, income: 0 });
  });

  it("gives no savings rate without income", () => {
    const section = buildSpendingSection({
      report: report({ income: 0 }),
      categoriesMeta: meta,
      uncategorizedLabel: "Other",
      year: 2025,
    })!;
    expect(section.savingsRate).toBeNull();
  });
});

describe("treasury section", () => {
  it("is skipped without followed accounts and reads the reserve at the period's end", () => {
    const report = {
      baseCurrency: "EUR",
      accountIds: ["a"],
      openingBalance: 1000,
      closingBalance: 1500,
      reserve: {
        monthsCovered: 4.2,
        cash: 8400,
        averageMonthlySpending: 2000,
        averageFrom: "2025-01",
        averageTo: "2025-12",
        history: [
          {
            month: "2025-12",
            date: "2025-12-31",
            cash: 8400,
            averageMonthlySpending: 2000,
            monthsCovered: 4.2,
          },
        ],
      },
    } as unknown as TreasuryReport;
    expect(buildTreasurySection(undefined, PAST)).toBeNull();
    expect(buildTreasurySection({ ...report, accountIds: [] }, PAST)).toBeNull();
    expect(buildTreasurySection(report, PAST)).toMatchObject({
      monthsCovered: 4.2,
      cash: 8400,
      measuredOn: "2025-12-31",
    });
  });
});

describe("income section", () => {
  const summary = (period: string, byMonth: Record<string, number>, total: number): IncomeSummary =>
    ({
      period,
      byMonth,
      byType: { DIVIDEND: total * 0.75, INTEREST: total * 0.25 },
      totalIncome: total,
      currency: "EUR",
      unconvertedCurrencies: [],
    }) as unknown as IncomeSummary;
  const all = summary("ALL", { "2021-03": 40, "2021-09": 60, "2025-02": 100 }, 200);
  const lastYear = summary("LAST_YEAR", { "2025-02": 100 }, 100);
  const forecast = {
    baseCurrency: "EUR",
    total: 600,
    confirmedTotal: 150,
    startDate: "2026-12-20",
    endDate: "2027-12-31",
  } as PassiveIncomeForecast;

  it("takes the period summary when the year has one", () => {
    const section = buildIncomeSection({
      summaries: [all, lastYear],
      forecast: undefined,
      year: 2025,
      currentYear: 2026,
      currency: "EUR",
    })!;
    expect(section).toMatchObject({
      received: 100,
      dividends: 75,
      interest: 25,
      forecast: null,
      unconvertedScope: "year",
    });
    expect(section.months[1]).toEqual({ month: "2025-02", amount: 100 });
  });

  it("sums an older year's months from the whole history, without a split by type", () => {
    const section = buildIncomeSection({
      summaries: [all, lastYear],
      forecast,
      year: 2021,
      currentYear: 2026,
      currency: "EUR",
    })!;
    expect(section).toMatchObject({ received: 100, dividends: null, interest: null });
    expect(section.forecast).toMatchObject({ total: 600, confirmed: 150 });
    // Les devises sans taux de l'historique entier ne sont pas forcément celles de 2021.
    expect(section.unconvertedScope).toBe("history");
  });

  it("is skipped with nothing received and nothing expected", () => {
    expect(
      buildIncomeSection({
        summaries: [all],
        forecast: undefined,
        year: 2019,
        currentYear: 2026,
        currency: "EUR",
      }),
    ).toBeNull();
  });
});

describe("envelopes section", () => {
  it("is skipped without an envelope", () => {
    expect(buildEnvelopesSection(undefined, PAST)).toBeNull();
    expect(
      buildEnvelopesSection(
        { ...fiscalOverview, accounts: [{ ...pea, envelopeType: null }] },
        PAST,
      ),
    ).toBeNull();
  });

  it("groups by envelope, flags the PER and places the milestones against the year", () => {
    const overview = { ...fiscalOverview, accounts: [lifeInsurance, pea, per] };
    const section = buildEnvelopesSection(overview, PAST)!;
    expect(section.rows.map((row) => row.key)).toEqual(
      expect.arrayContaining(["PEA", "ASSURANCE_VIE", "PER"]),
    );
    expect(section.rows.find((row) => row.key === "PER")?.taxNotComputed).toBe(true);
    // Le PEA a passé ses 5 ans en 2020 : plus rien à dire en 2025 ; l'assurance-vie, en 2028.
    expect(section.milestones).toEqual([
      expect.objectContaining({
        envelopeType: "ASSURANCE_VIE",
        state: "upcoming",
        date: "2028-03-15",
      }),
    ]);
    const in2020 = buildEnvelopesSection(overview, reportPeriod(2020, "2026-12-19"))!;
    expect(in2020.milestones.map((m) => [m.envelopeType, m.state])).toEqual([
      ["PEA", "reachedInYear"],
      ["ASSURANCE_VIE", "upcoming"],
    ]);
    const in2019 = buildEnvelopesSection(overview, reportPeriod(2019, "2026-12-19"))!;
    expect(in2019.milestones[0]).toMatchObject({ envelopeType: "PEA", state: "reachedSince" });
  });
});

describe("exposure section", () => {
  const exposure = {
    currency: "EUR",
    totalValue: 1000,
    countries: {
      taxonomyId: "regions",
      coveredValue: 900,
      uncoveredValue: 100,
      cryptoValue: 0,
      categories: [
        {
          categoryId: "US",
          categoryName: "United States",
          color: "",
          value: 600,
          percentage: 60,
          contributors: [],
        },
        {
          categoryId: "FR",
          categoryName: "France",
          color: "",
          value: 300,
          percentage: 30,
          contributors: [],
        },
        {
          categoryId: "__UNKNOWN__",
          categoryName: "Unknown",
          color: "",
          value: 100,
          percentage: 10,
          contributors: [],
        },
      ],
    },
    sectors: {
      taxonomyId: "industries_gics",
      coveredValue: 0,
      uncoveredValue: 0,
      cryptoValue: 0,
      categories: [],
    },
    assets: [],
  } as LookThroughExposure;

  it("keeps the real rows and the concentration, and is skipped when nothing is invested", () => {
    const section = buildExposureSection({
      exposure,
      categoryLabel: (_, id, name) => (id === "US" ? "États-Unis" : name),
    })!;
    // Le premier pays porte le même nom traduit que le tableau.
    expect(section.countryConcentration?.largest?.name).toBe("États-Unis");
    expect(section.countries.map((row) => row.id)).toEqual(["US", "FR"]);
    expect(section.sectors).toEqual([]);
    expect(section.countryConcentration?.count).toBe(2);
    expect(
      buildExposureSection({
        exposure: { ...exposure, totalValue: 0 },
        categoryLabel: (_, __, n) => n,
      }),
    ).toBeNull();
    expect(
      buildExposureSection({ exposure: undefined, categoryLabel: (_, __, n) => n }),
    ).toBeNull();
  });
});

describe("goals section", () => {
  const goal = (overrides: Partial<Goal>): Goal => ({
    id: "g",
    goalType: "home",
    title: "Goal",
    statusLifecycle: "active",
    statusHealth: "on_track",
    priority: 1,
    createdAt: "",
    updatedAt: "",
    ...overrides,
  });

  it("drops archived goals, puts active ones first and bounds the progress", () => {
    const section = buildGoalsSection(
      [
        goal({
          id: "done",
          statusLifecycle: "achieved",
          summaryCurrentValue: 10,
          summaryProgress: 1.4,
        }),
        goal({ id: "old", statusLifecycle: "archived" }),
        goal({ id: "home", summaryCurrentValue: 5000, summaryProgress: 0.5, targetAmount: 10000 }),
        goal({ id: "untracked" }),
      ],
      "EUR",
    )!;
    expect(section.goals.map((g) => g.id)).toEqual(["home", "untracked", "done"]);
    expect(section.goals[0]).toMatchObject({ progress: 0.5, target: 10000, currency: "EUR" });
    expect(section.goals[1].progress).toBeNull();
    expect(section.goals[2].progress).toBe(1);
    expect(buildGoalsSection([goal({ statusLifecycle: "archived" })], "EUR")).toBeNull();
    expect(buildGoalsSection(undefined, "EUR")).toBeNull();
  });
});

describe("debt section", () => {
  const debt = (loans: DebtRatio["loans"], ratio: number | null = 0.21): DebtRatio => ({
    baseCurrency: "EUR",
    ratio,
    monthlyPayments: loans.length ? 900 : 0,
    income: null,
    reference: 0.35,
    remainingCapital: 120000,
    loans,
    calculationQuality: { missingFxTransactions: 0, missingFxCurrencies: [] },
  });
  const loan = {
    id: "l",
    name: "Home loan",
    status: "active",
    remainingCapital: 120000,
  } as DebtRatio["loans"][number];

  it("is skipped without a liability and keeps the ratio otherwise", () => {
    expect(buildDebtSection(undefined)).toBeNull();
    expect(buildDebtSection(debt([]))).toBeNull();
    expect(buildDebtSection(debt([loan]))).toMatchObject({
      state: "ratio",
      ratio: 0.21,
      loans: [loan],
    });
  });
});

it("measures the current year's milestones against today", () => {
  const section = buildEnvelopesSection(
    {
      ...fiscalOverview,
      accounts: [
        {
          ...pea,
          seniority: {
            ...pea.seniority!,
            milestone: { years: 5, date: "2026-12-30", reached: false },
          },
        },
      ],
    },
    CURRENT,
  )!;
  expect(section.milestones[0].state).toBe("upcoming");
});
