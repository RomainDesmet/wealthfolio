import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { AccountEnvelopeOverview } from "@/lib/types";
import { fiscalOverview } from "@/features/envelopes/fiscal-fixtures.test-data";
import { render, screen } from "@/test/render";

import { AccountEnvelopeCard } from "./account-envelope-card";

const getAccountEnvelope = vi.hoisted(() => vi.fn());
const getEnvelopeFiscalOverview = vi.hoisted(() => vi.fn());

vi.mock("@/adapters", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/adapters")>()),
  getAccountEnvelope,
  getEnvelopeFiscalOverview,
}));

const account = {
  id: "av",
  name: "Life insurance",
  accountType: "SECURITIES",
  currency: "EUR",
  group: null,
  isActive: true,
};

function renderCard() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const Wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={client}>
      <MemoryRouter>{children}</MemoryRouter>
    </QueryClientProvider>
  );
  return render(<AccountEnvelopeCard accountId="av" today="2026-12-19" />, { wrapper: Wrapper });
}

beforeEach(() => {
  getAccountEnvelope.mockReset();
  getEnvelopeFiscalOverview.mockReset();
  getEnvelopeFiscalOverview.mockResolvedValue(fiscalOverview);
});

describe("AccountEnvelopeCard", () => {
  it("shows a guessed envelope as a suggestion to confirm", async () => {
    getAccountEnvelope.mockResolvedValue({
      account,
      envelope: null,
      suggestion: { envelopeType: "ASSURANCE_VIE", confidence: "ACCOUNT_TYPE" },
    } satisfies AccountEnvelopeOverview);
    const consoleError = vi.spyOn(console, "error").mockImplementation(() => undefined);
    renderCard();

    expect(await screen.findByText("No envelope")).toBeInTheDocument();
    // The settings link is a plain link: no Base UI warning about a button
    // rendered as something else.
    expect(consoleError.mock.calls.some((call) => String(call[0]).includes("nativeButton"))).toBe(
      false,
    );
    consoleError.mockRestore();
    expect(screen.getByText("Guessed from its account type: Assurance-vie")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Review and confirm" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Open the Envelopes settings" })).toHaveAttribute(
      "href",
      "/settings/envelopes",
    );
  });

  it("shows the envelope's seniority and fees", async () => {
    getAccountEnvelope.mockResolvedValue({
      account,
      envelope: {
        accountId: "av",
        envelopeType: "ASSURANCE_VIE",
        openingDate: "2016-02-29",
        firstDepositDate: null,
        holder: null,
        fees: {
          managementFeePct: 0.6,
          depositFeePct: null,
          custodyFeePct: null,
          custodyFeeAmount: null,
          arbitrationFeePct: null,
          arbitrationFeeAmount: null,
        },
        depositsBaseline: null,
        createdAt: "2026-12-19T00:00:00",
        updatedAt: "2026-12-19T00:00:00",
      },
      seniority: {
        since: "2016-02-29",
        years: 10,
        months: 9,
        milestone: { years: 8, date: "2024-02-28", reached: true },
      },
    } satisfies AccountEnvelopeOverview);
    renderCard();

    expect(await screen.findByText(/10 years and 9 months — 8 years since/)).toBeInTheDocument();
    expect(screen.getByText("Management 0.60%/yr")).toBeInTheDocument();
  });

  it("adds the latent tax, the next milestone and the fees", async () => {
    getAccountEnvelope.mockResolvedValue({
      account,
      envelope: {
        accountId: "av",
        envelopeType: "ASSURANCE_VIE",
        openingDate: "2020-03-15",
        firstDepositDate: null,
        holder: null,
        fees: {
          managementFeePct: 0.6,
          depositFeePct: null,
          custodyFeePct: null,
          custodyFeeAmount: null,
          arbitrationFeePct: null,
          arbitrationFeeAmount: null,
        },
        depositsBaseline: null,
        createdAt: "2026-12-19T00:00:00",
        updatedAt: "2026-12-19T00:00:00",
      },
      seniority: {
        since: "2020-03-15",
        years: 6,
        months: 9,
        milestone: { years: 8, date: "2028-03-15", reached: false },
      },
    } satisfies AccountEnvelopeOverview);
    renderCard();

    expect(await screen.findByText("Tax and fees")).toBeInTheDocument();
    expect(screen.getByText("€3,000.00")).toBeInTheDocument();
    expect(screen.getByText("€27,000.00")).toBeInTheDocument();
    expect(
      screen.getByText(
        (_, el) =>
          el?.tagName === "SPAN" &&
          el.textContent === "In 1 year and 2 months, the latent tax would fall by €875.00",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText("€6,100.00")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Details" })).toHaveAttribute(
      "href",
      "/insights?tab=envelopes",
    );
  });
});
