import { fireEvent, render, screen } from "@/test/render";
import type { ExposureBreakdown, Holding, LookThroughExposure } from "@/lib/types";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ConcentrationCard, TopMoversCard } from "./holdings-highlight-cards";

const privacy = vi.hoisted(() => ({ isBalanceHidden: false }));
vi.mock("@/hooks/use-balance-privacy", () => ({ useBalancePrivacy: () => privacy }));
vi.mock("@/components/ticker-avatar", () => ({ TickerAvatar: () => null }));
const stock = (id: string, value: number, change: number, percent: number) =>
  ({
    id,
    holdingType: "security",
    instrument: { id, symbol: id, name: `${id} company` },
    marketValue: { base: value, local: value },
    dayChange: { base: change, local: change },
    dayChangePct: percent,
  }) as Holding;
const holdings = [
  stock("AAA", 300, 30, 0.1),
  stock("BBB", 100, 10, 0.2),
  stock("CCC", 100, -5, -0.05),
];

beforeEach(() => {
  privacy.isBalanceHidden = false;
});

describe("holdings highlight cards", () => {
  it("switches daily ranking from amount to percentage and links to each holding", () => {
    render(
      <MemoryRouter>
        <TopMoversCard holdings={holdings} currency="USD" isLoading={false} />
      </MemoryRouter>,
    );
    expect(screen.getAllByRole("link")[0]).toHaveAttribute("href", "/holdings/AAA");
    fireEvent.click(screen.getByRole("button", { name: "%" }));
    expect(screen.getAllByRole("link")[0]).toHaveAttribute("href", "/holdings/BBB");
    expect(screen.getByRole("button", { name: "%" })).toHaveAttribute("aria-pressed", "true");
  });

  it("includes cash in concentration without listing cash as a holding", () => {
    const cash = { ...stock("cash", 500, 0, 0), holdingType: "cash" } as Holding;
    render(
      <MemoryRouter>
        <ConcentrationCard holdings={[...holdings, cash]} currency="USD" isLoading={false} />
      </MemoryRouter>,
    );
    expect(screen.getAllByText("30.00%").length).toBeGreaterThan(0);
    expect(screen.getByText("50.00%")).toBeInTheDocument();
    expect(screen.getAllByRole("link")).toHaveLength(3);
  });

  it("masks monetary values and performance percentages when privacy is enabled", () => {
    privacy.isBalanceHidden = true;
    const { container } = render(
      <MemoryRouter>
        <TopMoversCard holdings={holdings} currency="USD" isLoading={false} />
        <ConcentrationCard holdings={holdings} currency="USD" isLoading={false} />
      </MemoryRouter>,
    );
    expect(container.textContent).not.toContain("$30");
    expect(container.textContent).not.toContain("60.00%");
    expect(container.textContent).not.toContain("10.00%");
    expect(container.textContent).toContain("••••");
  });

  it("scores concentration as an equivalent number of equal lines, cash left out", () => {
    const cash = { ...stock("cash", 500, 0, 0), holdingType: "cash" } as Holding;
    render(
      <MemoryRouter>
        <ConcentrationCard holdings={[...holdings, cash]} currency="USD" isLoading={false} />
      </MemoryRouter>,
    );
    const score = screen.getByTestId("concentration-score");
    // Shares 60/20/20: 1 / (0.36 + 0.04 + 0.04) = 2.27 equal lines.
    expect(score).toHaveTextContent("≈ 2.3");
    expect(score).toHaveTextContent("lines of equal weight");
    expect(score).toHaveTextContent("Out of 3 invested lines (cash left out)");
    expect(score).toHaveTextContent("100.00%");
    // Without fund compositions, countries and sectors have nothing to measure.
    expect(score.textContent?.match(/—/g)).toHaveLength(2);
    expect(score.textContent).not.toMatch(/vous devriez|you should/i);
  });

  it("keeps the score and the largest positions beside a loan", () => {
    const loan = { ...stock("LOAN", -200, 0, 0), assetKind: "LIABILITY" } as Holding;
    const house = { ...stock("HOUSE", 900, 0, 0), assetKind: "PROPERTY" } as Holding;
    render(
      <MemoryRouter>
        <ConcentrationCard holdings={[...holdings, loan, house]} currency="USD" isLoading={false} />
      </MemoryRouter>,
    );
    // The house and the loan are not invested lines: still 3 lines, 60/20/20.
    const score = screen.getByTestId("concentration-score");
    expect(score).toHaveTextContent("≈ 2.3");
    expect(score).toHaveTextContent("Out of 3 invested lines (cash left out)");
    expect(screen.getAllByRole("link")[0]).toHaveAttribute("href", "/holdings/AAA");
  });

  it("measures countries and sectors on the covered part of the look-through exposure", () => {
    const breakdown = (
      taxonomyId: string,
      rows: [string, string, number][],
    ): ExposureBreakdown => ({
      taxonomyId,
      coveredValue: rows.filter(([id]) => !id.startsWith("__")).reduce((s, r) => s + r[2], 0),
      uncoveredValue: rows.find(([id]) => id === "__UNKNOWN__")?.[2] ?? 0,
      cryptoValue: 0,
      categories: rows.map(([categoryId, categoryName, value]) => ({
        categoryId,
        categoryName,
        color: "",
        value,
        percentage: value / 5,
        contributors: [],
      })),
    });
    const exposure: LookThroughExposure = {
      currency: "USD",
      totalValue: 500,
      assets: [],
      // Four equal countries over 400, 100 not covered: ≈ 4 countries.
      countries: breakdown("regions", [
        ["country_US", "United States", 100],
        ["country_JP", "Japan", 100],
        ["country_GB", "United Kingdom", 100],
        ["country_FR", "France", 100],
        ["__UNKNOWN__", "Unknown", 100],
      ]),
      sectors: breakdown("industries_gics", [["45", "Information Technology", 500]]),
    };
    render(
      <MemoryRouter>
        <ConcentrationCard
          holdings={holdings}
          exposure={exposure}
          currency="USD"
          isLoading={false}
        />
      </MemoryRouter>,
    );
    const score = screen.getByTestId("concentration-score");
    expect(score).toHaveTextContent("Equivalent countries≈ 4.0");
    expect(score).toHaveTextContent("Equivalent sectors≈ 1.0");
  });

  it("hides the score's shares when privacy is enabled", () => {
    privacy.isBalanceHidden = true;
    render(
      <MemoryRouter>
        <ConcentrationCard holdings={holdings} currency="USD" isLoading={false} />
      </MemoryRouter>,
    );
    const score = screen.getByTestId("concentration-score");
    expect(score).not.toHaveTextContent("100.00%");
    expect(score).toHaveTextContent("••••");
  });
});
