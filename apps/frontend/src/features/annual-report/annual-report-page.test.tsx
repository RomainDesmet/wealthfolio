import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import userEvent from "@testing-library/user-event";
import i18n from "i18next";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import type { ReactNode } from "react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import enReport from "@/i18n/locales/en/report.json";
import type { NetWorthHistoryPoint, NetWorthResponse } from "@/lib/types";
import { render, screen, waitFor, within } from "@/test/render";

import { AnnualReportButton, AnnualReportCard } from "./annual-report-entry";
import AnnualReportPage from "./annual-report-page";
import { buildGoalsSection, buildNetWorthSection } from "./report-sections";
import type { AnnualReportData, SectionState } from "./use-annual-report";

const reportCss = readFileSync(
  join(process.cwd(), "src/features/annual-report/annual-report.css"),
  "utf8",
);

const state = vi.hoisted(() => ({
  hidden: false,
  data: null as unknown as AnnualReportData,
  periods: [] as number[],
  /** Date de la première opération que rend la recherche. */
  firstActivity: "2022-03-01T00:00:00+00:00" as string | null,
  mobileApp: false,
}));

vi.mock("@/lib/settings-provider", () => ({
  useSettingsContext: () => ({ settings: { baseCurrency: "EUR", timezone: "UTC" } }),
}));
vi.mock("@/hooks/use-balance-privacy", () => ({
  useBalancePrivacy: () => ({ isBalanceHidden: state.hidden, toggleBalanceVisibility: vi.fn() }),
}));
vi.mock("@/hooks/use-platform", () => ({
  usePlatform: () => ({ isTauri: state.mobileApp, isMobile: state.mobileApp }),
}));
vi.mock("@/adapters", () => ({
  searchActivities: vi.fn(() =>
    Promise.resolve({
      data: state.firstActivity ? [{ date: state.firstActivity }] : [],
      meta: { totalRowCount: state.firstActivity ? 1 : 0 },
    }),
  ),
}));
// Un portefeuille bien coté : la plus ancienne cotation des titres détenus date d'hier.
// Le bilan ne doit pas en tirer ses années (c'était `oldestValuationDate`).
vi.mock("@/hooks/use-alternative-assets", () => ({
  useNetWorth: () => ({ data: { oldestValuationDate: "2026-12-18" } }),
}));
vi.mock("./use-annual-report", async (importOriginal) => ({
  ...(await importOriginal<typeof import("./use-annual-report")>()),
  useAnnualReport: ({ period }: { period: { year: number } }) => {
    state.periods.push(period.year);
    return state.data;
  },
}));

const point = (date: string, netWorth: number): NetWorthHistoryPoint => ({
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
});

const ready = <T,>(data: T | null): SectionState<T> => ({ status: "ready", data });
const empty = { status: "empty", data: null } as const;

function reportData(): AnnualReportData {
  return {
    netWorth: ready(
      buildNetWorthSection({
        history: [
          point("2024-12-31", 100_000),
          point("2025-06-30", 110_000),
          point("2025-12-31", 123_456),
        ],
        endSnapshot: {
          assets: {
            total: 123_456,
            breakdown: [{ category: "investments", name: "Investments", value: 123_456 }],
          },
        } as unknown as NetWorthResponse,
        currency: "EUR",
        categoryLabel: (_, name) => name,
      }),
    ),
    performance: empty,
    spending: { status: "off", data: null },
    treasury: { status: "off", data: null },
    income: { status: "error", data: null },
    envelopes: empty,
    exposure: empty,
    goals: ready(
      buildGoalsSection(
        [
          {
            id: "g",
            goalType: "home",
            title: "New roof",
            statusLifecycle: "active",
            statusHealth: "at_risk",
            priority: 1,
            summaryCurrentValue: 4000,
            summaryProgress: 0.4,
            targetAmount: 10_000,
            createdAt: "",
            updatedAt: "",
          },
        ],
        "EUR",
      ),
    ),
    debt: empty,
  };
}

function renderAt(path: string, ui: ReactNode = <AnnualReportPage />) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={[path]}>
        <Routes>
          <Route path="/report/annual" element={ui} />
          <Route path="*" element={ui} />
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

/** Le bilan s'affiche une fois la première opération connue. */
async function openReport(path = "/report/annual") {
  const view = renderAt(path);
  await screen.findByTestId("bilan-print");
  return view;
}

beforeAll(() => {
  i18n.addResourceBundle("en", "report", enReport, true, true);
});

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-12-19T12:00:00Z"));
  state.hidden = false;
  state.data = reportData();
  state.periods = [];
  state.firstActivity = "2022-03-01T00:00:00+00:00";
  state.mobileApp = false;
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe("AnnualReportPage", () => {
  it("opens on the last complete year and lists only the sections with data", async () => {
    await openReport();
    expect(screen.getByTestId("bilan-year")).toHaveTextContent("2025");
    expect(state.periods).toContain(2025);

    const contents = screen.getByRole("heading", { name: "Contents" })
      .nextElementSibling as HTMLElement;
    expect(
      within(contents)
        .getAllByRole("listitem")
        .map((li) => li.textContent),
    ).toEqual(["Net worth", "Goals"]);
    expect(screen.getByTestId("bilan-net-worth-end")).toHaveTextContent("€123,456");
    expect(screen.getByText("New roof")).toBeInTheDocument();
    expect(screen.getByText("At risk")).toBeInTheDocument();
    expect(screen.getByTestId("bilan-net-worth-curve")).toBeInTheDocument();
    // Les sections sans données sont nommées à l'écran, avec leur raison, jamais imprimées.
    const missing = screen.getByTestId("bilan-missing");
    expect(missing.closest(".bilan-no-print")).not.toBeNull();
    expect(missing).toHaveTextContent("Spending and income — Spending is turned off");
    expect(missing).toHaveTextContent("Passive income — could not be read");
    expect(missing).toHaveTextContent("Investment performance — no data for this year");
    expect(screen.queryByText("Investment performance", { selector: "h2" })).toBeNull();
  });

  it("offers the years from the first activity, not from today's quotes", async () => {
    await openReport();
    await userEvent.setup().click(screen.getByTestId("bilan-year-select"));
    const options = await screen.findAllByRole("option");
    expect(options.map((option) => option.textContent)).toEqual([
      "2026 (in progress, as of 12/19)",
      "2025",
      "2024",
      "2023",
      "2022",
    ]);
  });

  it("opens on the current year for someone who started this year", async () => {
    state.firstActivity = "2026-02-01T00:00:00+00:00";
    await openReport();
    expect(screen.getByTestId("bilan-year")).toHaveTextContent("2026");
    // Une année d'avant la première opération n'est pas proposée.
    expect(state.periods).not.toContain(2025);
  });

  it("says there is no data yet rather than printing only today's situations", async () => {
    state.firstActivity = null;
    state.data = { ...reportData(), netWorth: empty };
    await openReport();
    expect(screen.getByTestId("bilan-empty")).toHaveTextContent("No data yet for this year.");
    expect(screen.queryByTestId("bilan-sheet")).toBeNull();
    expect(screen.getByTestId("bilan-print")).toBeDisabled();
  });

  it("reads the year from the address and marks the current year as in progress", async () => {
    await openReport("/report/annual?year=2026");
    expect(screen.getByTestId("bilan-year")).toHaveTextContent("2026");
    expect(
      screen.getByText("Year in progress, figures up to December 19, 2026"),
    ).toBeInTheDocument();
    expect(screen.getByTestId("bilan-year-select")).toHaveTextContent(
      "2026 (in progress, as of 12/19)",
    );
  });

  it("falls back to the last complete year on a year out of range", async () => {
    await openReport("/report/annual?year=2031");
    expect(screen.getByTestId("bilan-year")).toHaveTextContent("2025");
  });

  it("does not open a year before the first activity", async () => {
    await openReport("/report/annual?year=2019");
    expect(screen.getByTestId("bilan-year")).toHaveTextContent("2025");
    expect(state.periods).not.toContain(2019);
  });

  it("waits for every section before printing, and says which ones are still read", async () => {
    state.data = { ...reportData(), debt: { status: "loading", data: null } };
    await openReport();
    expect(screen.getByTestId("bilan-print")).toBeDisabled();
    expect(screen.getByRole("status")).toHaveTextContent("8 of 9 sections read");
    expect(screen.getByTestId("bilan-pending")).toHaveTextContent("Still reading: Debt");
  });

  it("prints at once when amounts are visible", async () => {
    const print = vi.spyOn(window, "print").mockImplementation(() => undefined);
    const user = userEvent.setup();
    await openReport();
    await user.click(screen.getByTestId("bilan-print"));
    await waitFor(() => expect(print).toHaveBeenCalledTimes(1));
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("asks before printing in privacy mode, and hides the amounts again once printed", async () => {
    state.hidden = true;
    let printedValue = "";
    const print = vi.spyOn(window, "print").mockImplementation(() => {
      printedValue = screen.getByTestId("bilan-net-worth-end").textContent ?? "";
    });
    const user = userEvent.setup();
    await openReport();
    expect(screen.getByTestId("bilan-net-worth-end")).toHaveTextContent("••••");

    await user.click(screen.getByTestId("bilan-print"));
    expect(await screen.findByText("Print with the amounts?")).toBeInTheDocument();
    await user.click(screen.getByTestId("bilan-print-revealed"));
    await waitFor(() => expect(print).toHaveBeenCalledTimes(1));
    expect(printedValue).toBe("€123,456");

    // Sans `afterprint` (une vue web d'application n'en envoie pas toujours).
    await waitFor(() =>
      expect(screen.getByTestId("bilan-net-worth-end")).toHaveTextContent("••••"),
    );
  });

  it("can print in privacy mode with the amounts kept hidden", async () => {
    state.hidden = true;
    let printedValue = "";
    vi.spyOn(window, "print").mockImplementation(() => {
      printedValue = screen.getByTestId("bilan-net-worth-end").textContent ?? "";
    });
    const user = userEvent.setup();
    await openReport();
    await user.click(screen.getByTestId("bilan-print"));
    await user.click(await screen.findByTestId("bilan-print-hidden"));
    await waitFor(() => expect(printedValue).toBe("••••"));
  });

  it("offers no print button in the mobile app, which cannot print", async () => {
    state.mobileApp = true;
    renderAt("/report/annual");
    expect(await screen.findByTestId("bilan-year")).toHaveTextContent("2025");
    expect(screen.queryByTestId("bilan-print")).toBeNull();
  });

  it("explains the spending scope and the gap between the two gains", async () => {
    state.data = {
      ...reportData(),
      spending: ready({
        currency: "EUR",
        spent: 800,
        income: 1000,
        saved: 200,
        savingsRate: 0.2,
        categories: [],
        other: 0,
        months: [],
      }),
      performance: ready({
        currency: "EUR",
        total: {
          id: "total",
          name: "All",
          twr: 0.03,
          twrIsRoi: false,
          mwr: 0.03,
          gain: 4600,
          volatility: null,
          maxDrawdown: null,
        },
        accounts: [],
      }),
    };
    await openReport();
    expect(screen.getByText(/without any view filter/)).toBeInTheDocument();
    expect(screen.getByText(/a small gap between them is normal/)).toBeInTheDocument();
  });
});

describe("print layout", () => {
  it("lays out A4 pages with the report's name and page numbers", async () => {
    const { container } = await openReport();
    const pageCss = container.querySelector("style")?.textContent ?? "";
    expect(pageCss).toContain("size: A4");
    expect(pageCss).toContain('"Wealth report 2025"');
    expect(pageCss).toContain('counter(page) " / " counter(pages)');
  });

  it("draws no SVG rect, which the app's print sheet would flatten", async () => {
    const { container } = await openReport();
    expect(container.querySelectorAll("svg path").length).toBeGreaterThan(0);
    expect(container.querySelectorAll("svg rect")).toHaveLength(0);
  });

  it("hides the app's controls, forces paper colours and breaks pages between chapters", () => {
    const print = reportCss.slice(reportCss.indexOf("@media print"));
    expect(print).toMatch(/\.bilan-no-print\s*\{\s*display:\s*none !important;/);
    expect(print).toMatch(/\.bilan-cover\s*\{\s*break-after:\s*page;/);
    expect(print).toMatch(/\.bilan-chapter\s*\{\s*break-before:\s*page;/);
    expect(print).toMatch(/--bilan-paper:\s*#fff;/);
    expect(print).toMatch(/\.bilan-section,[^{]*\{\s*break-inside:\s*avoid;/);
  });

  it("touches the page background only while the report is shown", () => {
    // La feuille reste chargée après le bilan : une règle nue sur `html, body` blanchirait
    // l'impression de toute autre page de l'application.
    const print = reportCss.slice(reportCss.indexOf("@media print"));
    expect(print).not.toMatch(/(^|[\s,{])(html|body)\s*[,{]/);
    expect(print).toMatch(/body:has\(\.bilan-screen\)/);
  });
});

describe("entry points", () => {
  it("links the dashboard button to the report", () => {
    renderAt("/", <AnnualReportButton />);
    expect(screen.getByTestId("annual-report-button")).toHaveAttribute("href", "/report/annual");
  });

  it("opens the chosen year from the settings card", async () => {
    renderAt("/settings/exports", <AnnualReportCard />);
    expect(await screen.findByRole("link", { name: "Open the report" })).toHaveAttribute(
      "href",
      "/report/annual?year=2025",
    );
  });

  it("opens the current year from the card for someone who started this year", async () => {
    state.firstActivity = "2026-02-01T00:00:00+00:00";
    renderAt("/settings/exports", <AnnualReportCard />);
    await waitFor(() =>
      expect(screen.getByRole("link", { name: "Open the report" })).toHaveAttribute(
        "href",
        "/report/annual?year=2026",
      ),
    );
  });

  it("shows neither entry in the mobile app", () => {
    state.mobileApp = true;
    renderAt("/", <AnnualReportButton />);
    expect(screen.queryByTestId("annual-report-button")).toBeNull();
    renderAt("/settings/exports", <AnnualReportCard />);
    expect(screen.queryByTestId("annual-report-card")).toBeNull();
  });
});
