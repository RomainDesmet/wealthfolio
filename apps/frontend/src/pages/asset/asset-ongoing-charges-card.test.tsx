import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Asset } from "@/lib/types";
import { render, screen } from "@/test/render";

import { mayBeFund } from "@/features/envelopes/fiscal-format";
import { resetProviderReads } from "@/features/envelopes/use-envelope-fiscal";

import { AssetOngoingChargesCard } from "./asset-ongoing-charges-card";

const adapters = vi.hoisted(() => ({
  getAssetOngoingCharges: vi.fn(),
  saveAssetOngoingCharges: vi.fn(),
  readProviderOngoingCharges: vi.fn(),
}));

vi.mock("@/adapters", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/adapters")>()),
  ...adapters,
}));

function renderCard() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const Wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={client}>{children}</QueryClientProvider>
  );
  return render(<AssetOngoingChargesCard assetId="ETF-B" positionValue={10000} currency="EUR" />, {
    wrapper: Wrapper,
  });
}

beforeEach(() => {
  for (const fn of Object.values(adapters)) fn.mockReset();
  resetProviderReads();
  adapters.readProviderOngoingCharges.mockResolvedValue({
    read: 0,
    notFound: 0,
    failed: 0,
    left: 0,
  });
});

describe("AssetOngoingChargesCard", () => {
  it("shows the provider's ongoing charges and what they cost on the position", async () => {
    adapters.getAssetOngoingCharges.mockResolvedValue({
      assetId: "ETF-B",
      userPct: null,
      providerPct: 0.2,
      effectivePct: 0.2,
      source: "PROVIDER",
    });
    renderCard();

    expect(await screen.findByText("0.20% per year")).toBeInTheDocument();
    expect(screen.getByText("provider")).toBeInTheDocument();
    expect(screen.getByText("€20.00")).toBeInTheDocument();
  });

  it("asks the provider once when the charges are unknown, then shows its figure", async () => {
    const unknown = {
      assetId: "ETF-B",
      userPct: null,
      providerPct: null,
      effectivePct: null,
      source: null,
    };
    const known = { ...unknown, providerPct: 0.2, effectivePct: 0.2, source: "PROVIDER" };
    adapters.getAssetOngoingCharges.mockResolvedValueOnce(unknown).mockResolvedValue(known);
    adapters.readProviderOngoingCharges.mockResolvedValue({
      read: 1,
      notFound: 0,
      failed: 0,
      left: 0,
    });
    renderCard();

    expect(await screen.findByText("0.20% per year")).toBeInTheDocument();
    expect(adapters.readProviderOngoingCharges).toHaveBeenCalledTimes(1);
    expect(adapters.readProviderOngoingCharges).toHaveBeenCalledWith(["ETF-B"]);
  });

  it("does not ask the provider when the charges are known", async () => {
    adapters.getAssetOngoingCharges.mockResolvedValue({
      assetId: "ETF-B",
      userPct: null,
      providerPct: 0.2,
      effectivePct: 0.2,
      source: "PROVIDER",
    });
    renderCard();

    expect(await screen.findByText("0.20% per year")).toBeInTheDocument();
    expect(adapters.readProviderOngoingCharges).not.toHaveBeenCalled();
  });

  it("saves an entered rate, and can go back to the provider's", async () => {
    const user = userEvent.setup();
    adapters.getAssetOngoingCharges.mockResolvedValue({
      assetId: "ETF-B",
      userPct: 0.3,
      providerPct: 0.2,
      effectivePct: 0.3,
      source: "USER",
    });
    adapters.saveAssetOngoingCharges.mockImplementation((assetId: string, pct: number | null) =>
      Promise.resolve({
        assetId,
        userPct: pct,
        providerPct: 0.2,
        effectivePct: pct ?? 0.2,
        source: pct == null ? "PROVIDER" : "USER",
      }),
    );
    renderCard();

    expect(await screen.findByText("entered")).toBeInTheDocument();
    expect(screen.getByText("The provider gives 0.20%.")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Edit the ongoing charges" }));
    const input = screen.getByRole("textbox", { name: "Ongoing charges (TER)" });
    await user.clear(input);
    await user.type(input, "25");
    expect(screen.getByText("Enter a rate between 0 and 20 %.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();

    await user.clear(input);
    await user.type(input, "0.45");
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(adapters.saveAssetOngoingCharges).toHaveBeenCalledWith("ETF-B", 0.45);
    expect(await screen.findByText("0.45% per year")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Edit the ongoing charges" }));
    await user.click(screen.getByRole("button", { name: "Use the provider's 0.20%" }));
    expect(adapters.saveAssetOngoingCharges).toHaveBeenLastCalledWith("ETF-B", null);
  });
});

describe("mayBeFund", () => {
  const asset = (patch: Partial<Asset>): Asset => ({
    id: "X",
    kind: "INVESTMENT",
    quoteMode: "MARKET",
    quoteCcy: "EUR",
    createdAt: "",
    updatedAt: "",
    ...patch,
  });

  it("leaves out stocks, crypto and bonds", () => {
    expect(
      mayBeFund(asset({ instrumentType: "EQUITY", metadata: { profile: { quoteType: "ETF" } } })),
    ).toBe(true);
    expect(mayBeFund(asset({ instrumentType: "EQUITY" }))).toBe(true);
    expect(
      mayBeFund(
        asset({ instrumentType: "EQUITY", metadata: { profile: { quoteType: "EQUITY" } } }),
      ),
    ).toBe(false);
    expect(mayBeFund(asset({ instrumentType: "CRYPTO" }))).toBe(false);
    expect(mayBeFund(asset({ instrumentType: "BOND" }))).toBe(false);
    expect(mayBeFund(null)).toBe(false);
  });
});
