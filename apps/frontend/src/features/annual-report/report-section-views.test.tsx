import i18n from "i18next";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { beforeAll, describe, expect, it } from "vitest";

import { fiscalOverview, pea } from "@/features/envelopes/fiscal-fixtures.test-data";
import enPerformance from "@/i18n/locales/en/performance.json";
import enReport from "@/i18n/locales/en/report.json";
import type { NetWorthHistoryPoint, NetWorthResponse } from "@/lib/types";
import { render, screen } from "@/test/render";

import { EnvelopesView, IncomeView, NetWorthView, PerformanceView } from "./report-section-views";
import {
  buildEnvelopesSection,
  buildNetWorthSection,
  type IncomeSection,
  type PerformanceSection,
} from "./report-sections";
import { reportPeriod } from "./report-year";

const TODAY = "2026-12-19";

beforeAll(() => {
  i18n.addResourceBundle("en", "report", enReport, true, true);
  i18n.addResourceBundle("en", "performance", enPerformance, true, true);
});

const point = (
  date: string,
  netWorth: number,
  extra: Partial<NetWorthHistoryPoint> = {},
): NetWorthHistoryPoint => ({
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
});

describe("net worth view", () => {
  it("warns about the badly valued days it left out", () => {
    const data = buildNetWorthSection({
      history: [
        point("2024-12-31", 1000),
        point("2025-03-31", 0, {
          valueStatus: "unavailable",
          missingFx: [{ itemId: "a", fromCurrency: "USD", toCurrency: "EUR" }],
        }),
        point("2025-04-01", 0, { valueStatus: "unavailable" }),
        point("2025-12-31", 1300),
      ],
      endSnapshot: { assets: { total: 1300, breakdown: [] } } as unknown as NetWorthResponse,
      currency: "EUR",
      categoryLabel: (_, name) => name,
    })!;
    render(<NetWorthView data={data} period={reportPeriod(2025, TODAY)} />);
    expect(screen.getByTestId("bilan-net-worth-incomplete")).toHaveTextContent(
      "Incomplete valuation on 2 days: they are left out. Missing exchange rate: USD → EUR.",
    );
  });
});

describe("envelopes view", () => {
  it("counts accounts with plural forms and says a milestone came after the year", () => {
    const later = { ...pea, account: { ...pea.account, id: "pea-2", name: "Second PEA" } };
    const data = buildEnvelopesSection(
      { ...fiscalOverview, accounts: [pea, later] },
      reportPeriod(2019, TODAY),
    )!;
    render(<EnvelopesView data={data} period={reportPeriod(2019, TODAY)} />);
    expect(screen.getByText(/2 accounts/)).toBeInTheDocument();
    expect(screen.getAllByText("Reached after 2019")).toHaveLength(2);
  });
});

describe("performance view", () => {
  const row = (id: string, twr: number, twrIsRoi: boolean) => ({
    id,
    name: id,
    twr,
    twrIsRoi,
    mwr: null,
    gain: 100,
  });
  const section = (totalIsRoi: boolean): PerformanceSection => ({
    currency: "EUR",
    total: { ...row("total", 0.05, totalIsRoi), volatility: null, maxDrawdown: null },
    accounts: [row("broker", 0.08, false), row("pea", 0.03, true)],
  });

  it("names a return on cost as such, never as TWR", () => {
    render(<PerformanceView data={section(true)} />);
    expect(screen.getByText("Return on investment (ROI)")).toBeInTheDocument();
    expect(screen.queryByText("Time-weighted return")).not.toBeInTheDocument();
    expect(screen.getByTestId("bilan-twr-pea")).toHaveTextContent("ROI*");
    expect(screen.getByTestId("bilan-twr-broker")).not.toHaveTextContent("ROI");
    expect(screen.getByTestId("bilan-twr-roi-note")).toHaveTextContent(
      "time-weighted return unavailable here",
    );
  });

  it("keeps the TWR label when the TWR is there", () => {
    render(
      <PerformanceView data={{ ...section(false), accounts: [row("broker", 0.08, false)] }} />,
    );
    expect(screen.getByText("Time-weighted return")).toBeInTheDocument();
    expect(screen.queryByTestId("bilan-twr-roi-note")).not.toBeInTheDocument();
  });
});

describe("income view", () => {
  const income = (scope: IncomeSection["unconvertedScope"]): IncomeSection => ({
    currency: "EUR",
    received: 100,
    dividends: null,
    interest: null,
    months: [],
    unconvertedCurrencies: ["JPY"],
    unconvertedScope: scope,
    forecast: null,
  });

  it("names the year's unconverted currencies, and only hints at the whole history's", () => {
    const { unmount } = render(
      <IncomeView data={income("year")} period={reportPeriod(2025, TODAY)} />,
    );
    expect(screen.getByTestId("bilan-income-unconverted")).toHaveTextContent(
      "Not included, no exchange rate: JPY",
    );
    unmount();
    render(<IncomeView data={income("history")} period={reportPeriod(2021, TODAY)} />);
    expect(screen.getByTestId("bilan-income-unconverted")).toHaveTextContent(
      "some of it may be missing from this year",
    );
  });
});

describe("report locales", () => {
  const root = join(process.cwd(), "src/i18n/locales");
  const locales = readdirSync(root).filter((name) =>
    readdirSync(join(root, name)).includes("report.json"),
  );

  it.each(locales)("%s counts accounts and days with plural forms", (locale) => {
    const report = JSON.parse(readFileSync(join(root, locale, "report.json"), "utf8")) as {
      envelopes: Record<string, unknown>;
      net_worth: Record<string, unknown>;
    };
    expect(report.envelopes.accounts).toBeUndefined();
    for (const [group, key] of [
      [report.envelopes, "accounts"],
      [report.net_worth, "incomplete"],
    ] as const) {
      expect(group[`${key}_one`]).toEqual(expect.any(String));
      expect(group[`${key}_other`]).toMatch(/\{\{count\}\}/);
    }
  });
});
