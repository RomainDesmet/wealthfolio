import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { fiscalOverview, lifeInsurance, pea } from "@/features/envelopes/fiscal-fixtures.test-data";
import { render, screen, waitFor, within } from "@/test/render";
import { findTooltip } from "@/test/tooltip";

import { groupFiscalByEnvelope } from "@/features/envelopes/fiscal-format";
import { resetProviderReads } from "@/features/envelopes/use-envelope-fiscal";

import EnvelopesFiscalPage from "./envelopes-fiscal-page";

const adapters = vi.hoisted(() => ({
  getEnvelopeFiscalOverview: vi.fn(),
  saveEnvelopeFiscalSettings: vi.fn(),
  readProviderOngoingCharges: vi.fn(),
}));

vi.mock("@/adapters", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/adapters")>()),
  ...adapters,
}));

function renderPage() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const Wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={client}>
      <MemoryRouter>{children}</MemoryRouter>
    </QueryClientProvider>
  );
  return render(<EnvelopesFiscalPage />, { wrapper: Wrapper });
}

beforeEach(() => {
  localStorage.removeItem("privacy-settings");
  for (const fn of Object.values(adapters)) fn.mockReset();
  resetProviderReads();
  adapters.readProviderOngoingCharges.mockResolvedValue({
    read: 0,
    notFound: 0,
    failed: 0,
    left: 0,
  });
  adapters.getEnvelopeFiscalOverview.mockResolvedValue(fiscalOverview);
  adapters.saveEnvelopeFiscalSettings.mockImplementation((settings: object) =>
    Promise.resolve(settings),
  );
});

afterEach(() => {
  localStorage.removeItem("privacy-settings");
});

describe("EnvelopesFiscalPage", () => {
  it("sums the latent tax, the yearly fees and what fees cost over 20 years", async () => {
    renderPage();

    expect(await screen.findByText("Fees per year")).toBeInTheDocument();
    expect(screen.getByText("€3,372.00")).toBeInTheDocument();
    expect(screen.getByText("€42,628.00")).toBeInTheDocument();
    expect(screen.getByText("€262.00")).toBeInTheDocument();
    expect(screen.getByText("What fees cost over 20 years")).toBeInTheDocument();
    expect(screen.getByText("€6,740.00")).toBeInTheDocument();
    expect(
      screen.getByText("At an assumed gross return of 5% a year, compared with no fees"),
    ).toBeInTheDocument();
    expect(screen.getByText("Estimate, outside any personal situation.")).toBeInTheDocument();
  });

  it("groups accounts by envelope, with the next milestone and the PER explained", async () => {
    renderPage();

    const av = (await screen.findByRole("link", { name: "Life insurance A" })).closest("li")!;
    expect(
      within(av).getByText((_, el) =>
        el?.tagName === "SPAN" &&
        el.textContent === "In 1 year and 2 months, the latent tax would fall by €875.00"
          ? true
          : false,
      ),
    ).toBeInTheDocument();
    expect(within(av).getByText("€3,000.00")).toBeInTheDocument();
    expect(within(av).getByText("€27,000.00")).toBeInTheDocument();

    const per = screen.getByRole("link", { name: "Retirement plan" }).closest("li")!;
    expect(within(per).getByText("At exit")).toBeInTheDocument();
    expect(
      screen.getByText(/PER: taxed at exit depending on choices/, { selector: "p" }),
    ).toBeInTheDocument();
  });

  it("explains the latent tax on hover", async () => {
    const user = userEvent.setup();
    renderPage();

    const av = (await screen.findByRole("link", { name: "Life insurance A" })).closest("li")!;
    await user.hover(within(av).getByText("€3,000.00"));
    const tooltip = await findTooltip();
    expect(within(tooltip).getByText("Income tax 12.8%")).toBeInTheDocument();
    expect(within(tooltip).getByText("Social charges 17.2%")).toBeInTheDocument();
    expect(within(tooltip).getByText("€1,720.00")).toBeInTheDocument();
  });

  it("lists the costliest lines with where their charges come from", async () => {
    renderPage();

    const lines = (await screen.findByText("Costliest lines")).closest("div")!.parentElement!;
    expect(within(lines).getByRole("link", { name: "World equity fund" })).toHaveAttribute(
      "href",
      "/holdings/FUND-A",
    );
    expect(within(lines).getByText("provider")).toBeInTheDocument();
    expect(within(lines).getByText("entered")).toBeInTheDocument();
    expect(
      within(lines).getByRole("link", { name: "Charges unknown: enter them" }),
    ).toHaveAttribute("href", "/holdings/FUND-C");
  });

  it("switches the horizon and saves the household and the assumed return", async () => {
    const user = userEvent.setup();
    renderPage();

    await screen.findByText("What fees cost over 20 years");
    await user.click(screen.getByRole("button", { name: "30 years" }));
    expect(screen.getByText("What fees cost over 30 years")).toBeInTheDocument();
    expect(screen.getByText("€13,600.00")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Couple" }));
    expect(adapters.saveEnvelopeFiscalSettings).toHaveBeenCalledWith({
      household: "COUPLE",
      assumedReturnPct: 5,
    });

    const input = screen.getByRole("textbox");
    await user.clear(input);
    await user.type(input, "3.5{Enter}");
    expect(adapters.saveEnvelopeFiscalSettings).toHaveBeenLastCalledWith({
      household: "SINGLE",
      assumedReturnPct: 3.5,
    });
  });

  it("hides amounts when balances are hidden", async () => {
    localStorage.setItem("privacy-settings", "true");
    renderPage();

    await screen.findByText("Fees per year");
    expect(screen.queryByText("€3,372.00")).not.toBeInTheDocument();
    expect(screen.getAllByText("••••").length).toBeGreaterThan(5);
  });

  it("asks the provider once for the funds whose charges are unknown", async () => {
    const withUnknown = {
      ...fiscalOverview,
      accounts: [
        { ...pea, fees: pea.fees && { ...pea.fees, positionsUnknownValue: 5000 } },
        lifeInsurance,
      ],
    };
    adapters.getEnvelopeFiscalOverview.mockResolvedValue(withUnknown);
    const { unmount } = renderPage();
    await screen.findByText("Fees per year");
    expect(adapters.readProviderOngoingCharges).toHaveBeenCalledTimes(1);
    expect(adapters.readProviderOngoingCharges).toHaveBeenCalledWith(undefined);

    unmount();
    renderPage();
    await screen.findByText("Fees per year");
    expect(adapters.readProviderOngoingCharges).toHaveBeenCalledTimes(1);
  });

  it("lists only the twelve costliest lines of all those the server sends", async () => {
    const line = fiscalOverview.feeLines[0];
    adapters.getEnvelopeFiscalOverview.mockResolvedValue({
      ...fiscalOverview,
      feeLines: Array.from({ length: 15 }, (_, n) => ({
        ...line,
        assetId: `FUND-${n}`,
        name: `Fund ${n}`,
      })),
    });
    renderPage();

    const lines = (await screen.findByText("Costliest lines")).closest("div")!.parentElement!;
    expect(within(lines).getAllByRole("listitem")).toHaveLength(12);
    expect(within(lines).queryByText("Fund 12")).not.toBeInTheDocument();
  });

  it("does not ask the provider again in the session after a failed read", async () => {
    adapters.getEnvelopeFiscalOverview.mockResolvedValue({
      ...fiscalOverview,
      accounts: [
        { ...pea, fees: pea.fees && { ...pea.fees, positionsUnknownValue: 5000 } },
        lifeInsurance,
      ],
    });
    adapters.readProviderOngoingCharges.mockRejectedValue(new Error("timeout"));
    const { unmount } = renderPage();
    await screen.findByText("Fees per year");
    await waitFor(() => expect(adapters.readProviderOngoingCharges).toHaveBeenCalledTimes(1));
    // Let the rejection settle before the view opens again.
    await new Promise((resolve) => setTimeout(resolve, 0));

    unmount();
    renderPage();
    await screen.findByText("Fees per year");
    expect(adapters.readProviderOngoingCharges).toHaveBeenCalledTimes(1);
  });

  it("does not ask the provider when every fund's charges are known", async () => {
    renderPage();
    await screen.findByText("Fees per year");
    expect(adapters.readProviderOngoingCharges).not.toHaveBeenCalled();
  });

  it("shows a dash, not 0 €, for the fees of an account without envelope", async () => {
    adapters.getEnvelopeFiscalOverview.mockResolvedValue({
      ...fiscalOverview,
      accounts: [
        pea,
        {
          ...lifeInsurance,
          envelopeType: null,
          tax: undefined,
          fees: lifeInsurance.fees && {
            ...lifeInsurance.fees,
            yearlyTotal: 0,
            positionsUnknownValue: 0,
          },
        },
      ],
    });
    renderPage();

    const row = (await screen.findByRole("link", { name: "Life insurance A" })).closest("li");
    expect(row).not.toBeNull();
    // Gain, latent tax, fees per year and their cost over 20 years.
    expect(within(row as HTMLElement).getAllByText("—")).toHaveLength(4);
  });

  it("invites to set envelopes when none is set", async () => {
    adapters.getEnvelopeFiscalOverview.mockResolvedValue({
      ...fiscalOverview,
      accounts: [{ ...pea, envelopeType: null }],
    });
    renderPage();

    expect(await screen.findByText("No envelope yet")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Open the Envelopes settings" })).toHaveAttribute(
      "href",
      "/settings/envelopes",
    );
  });
});

describe("groupFiscalByEnvelope", () => {
  it("follows the envelope order and sums each group", () => {
    const groups = groupFiscalByEnvelope([lifeInsurance, pea, { ...pea, envelopeType: null }]);
    expect(groups.map((g) => g.key)).toEqual(["PEA", "ASSURANCE_VIE", "NONE"]);
    expect(groups[1]).toMatchObject({ value: 30000, latentTax: 3000, yearlyFees: 240 });
  });
});
