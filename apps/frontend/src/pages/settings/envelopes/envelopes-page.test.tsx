import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { AccountEnvelopeOverview } from "@/lib/types";
import { render, screen, within } from "@/test/render";

import EnvelopesPage from "./envelopes-page";

const adapters = vi.hoisted(() => ({
  getAccountEnvelopes: vi.fn(),
  getAccountEnvelope: vi.fn(),
  saveAccountEnvelope: vi.fn(),
  deleteAccountEnvelope: vi.fn(),
  getEnvelopeRules: vi.fn(),
  saveEnvelopeRuleSet: vi.fn(),
  deleteEnvelopeRuleSet: vi.fn(),
}));

vi.mock("@/adapters", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/adapters")>()),
  ...adapters,
}));

vi.mock("@/lib/settings-provider", () => ({
  useSettingsContext: () => ({ settings: { baseCurrency: "EUR", timezone: "Europe/Paris" } }),
}));

const summary = (id: string, name: string, accountType = "SECURITIES") => ({
  id,
  name,
  accountType,
  currency: "EUR",
  group: null,
  isActive: true,
});

const confirmedPea: AccountEnvelopeOverview = {
  account: summary("pea", "Broker PEA"),
  envelope: {
    accountId: "pea",
    envelopeType: "PEA",
    openingDate: "2024-03-12",
    firstDepositDate: null,
    holder: null,
    fees: {
      managementFeePct: null,
      depositFeePct: null,
      custodyFeePct: null,
      custodyFeeAmount: 20,
      arbitrationFeePct: null,
      arbitrationFeeAmount: null,
    },
    depositsBaseline: null,
    createdAt: "2026-12-19T00:00:00",
    updatedAt: "2026-12-19T00:00:00",
  },
  seniority: {
    since: "2024-03-12",
    years: 2,
    months: 9,
    milestone: { years: 5, date: "2029-03-12", reached: false },
  },
  fill: {
    kind: "DEPOSIT_CEILING",
    basis: "DEPOSITS",
    ceiling: 150000,
    currency: "EUR",
    used: 93000,
    remaining: 57000,
    depositCount: 4,
    notes: [],
    ruleEffectiveFrom: "2026-01-01",
    ruleSourceUrl: "https://www.service-public.gouv.fr/particuliers/vosdroits/F2385",
  },
};

const suggestedLivret: AccountEnvelopeOverview = {
  account: summary("livret", "Livret A family", "CASH"),
  envelope: null,
  suggestion: { envelopeType: "LIVRET_A", confidence: "NAME" },
};

function renderPage() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const Wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={client}>
      <MemoryRouter>{children}</MemoryRouter>
    </QueryClientProvider>
  );
  return render(<EnvelopesPage />, { wrapper: Wrapper });
}

beforeEach(() => {
  localStorage.removeItem("privacy-settings");
  for (const fn of Object.values(adapters)) fn.mockReset();
  adapters.getAccountEnvelopes.mockResolvedValue([confirmedPea, suggestedLivret]);
  adapters.getEnvelopeRules.mockResolvedValue([]);
  adapters.saveAccountEnvelope.mockImplementation((accountId: string, facts: object) =>
    Promise.resolve({
      accountId,
      ...facts,
      createdAt: "2026-12-19T00:00:00",
      updatedAt: "2026-12-19T00:00:00",
    }),
  );
});

afterEach(() => {
  localStorage.removeItem("privacy-settings");
});

describe("EnvelopesPage", () => {
  it("groups confirmed accounts by envelope with seniority, fill and fees", async () => {
    renderPage();

    const pea = (await screen.findByRole("link", { name: "Broker PEA" })).closest("section")!;
    expect(within(pea).getByRole("heading", { name: /PEA/ })).toBeInTheDocument();
    expect(within(pea).getByText(/2 years and 9 months — 5 years on/)).toBeInTheDocument();
    expect(within(pea).getByText("Ceiling reached at 62%")).toBeInTheDocument();
    expect(within(pea).getByText(/Custody €20\.00\/yr/)).toBeInTheDocument();
    expect(within(pea).getByRole("link", { name: "source" })).toHaveAttribute(
      "href",
      "https://www.service-public.gouv.fr/particuliers/vosdroits/F2385",
    );
  });

  it("says by how much a livret's balance is above its ceiling", async () => {
    const livret: AccountEnvelopeOverview = {
      account: summary("livret-a", "Savings", "CASH"),
      envelope: {
        ...confirmedPea.envelope!,
        accountId: "livret-a",
        envelopeType: "LIVRET_A",
      },
      fill: {
        kind: "BALANCE_CEILING",
        basis: "BALANCE",
        ceiling: 22950,
        currency: "EUR",
        used: 23400,
        remaining: 0,
        depositCount: 0,
        notes: ["INTEREST_CAN_EXCEED"],
        valuedOn: "2026-12-18",
        ruleEffectiveFrom: "2026-01-01",
      },
    };
    adapters.getAccountEnvelopes.mockResolvedValue([livret]);
    renderPage();

    const section = (await screen.findByRole("link", { name: "Savings" })).closest("section")!;
    expect(within(section).getByText("Ceiling reached at 102%")).toBeInTheDocument();
    expect(within(section).getByText(/€450\.00/)).toBeInTheDocument();
    expect(within(section).getByText(/^\s*above the ceiling$/)).toBeInTheDocument();
    expect(within(section).getByText(/^Balance on .*2026/)).toBeInTheDocument();
  });

  it("shows a PEA's room under the ceiling it shares with its PEA-PME", async () => {
    const pea: AccountEnvelopeOverview = {
      ...confirmedPea,
      fill: {
        ...confirmedPea.fill!,
        used: 100000,
        remaining: 0,
        sharedCeiling: { ceiling: 225000, used: 225000 },
        sharedWithAccountIds: ["pme"],
        notes: ["SHARED_CEILING_LIMITS"],
      },
    };
    adapters.getAccountEnvelopes.mockResolvedValue([pea]);
    renderPage();

    const section = (await screen.findByRole("link", { name: "Broker PEA" })).closest("section")!;
    expect(within(section).getByText(/^PEA and PEA-PME combined ceiling:/)).toHaveTextContent(
      "PEA and PEA-PME combined ceiling: €225,000.00 of €225,000.00",
    );
    expect(
      within(section).getByText(/combined ceiling leaves less room than the PEA's own/),
    ).toBeInTheDocument();
  });

  it("only suggests an envelope, and saves it once confirmed", async () => {
    renderPage();

    const toConfirm = (await screen.findByText("To confirm")).closest("section")!;
    expect(within(toConfirm).getByText("Guessed from its name: Livret A")).toBeInTheDocument();
    expect(adapters.saveAccountEnvelope).not.toHaveBeenCalled();

    await userEvent.click(within(toConfirm).getByRole("button", { name: "Review and confirm" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Confirm" }));

    expect(adapters.saveAccountEnvelope).toHaveBeenCalledTimes(1);
    const [accountId, facts] = adapters.saveAccountEnvelope.mock.calls[0] as [string, unknown];
    expect(accountId).toBe("livret");
    expect(facts).toMatchObject({ envelopeType: "LIVRET_A", openingDate: null });
  });

  it("hides what is used and left when balances are hidden", async () => {
    localStorage.setItem("privacy-settings", "true");
    renderPage();

    const pea = (await screen.findByRole("link", { name: "Broker PEA" })).closest("section")!;
    expect(within(pea).getByText("Ceiling reached at ••")).toBeInTheDocument();
    expect(within(pea).queryByText(/93,000/)).not.toBeInTheDocument();
    expect(within(pea).queryByText(/57,000/)).not.toBeInTheDocument();
  });
});
