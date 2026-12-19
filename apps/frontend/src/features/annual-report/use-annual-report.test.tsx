import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";

import type { PerformanceResult } from "@/lib/types";
import { renderHook, waitFor } from "@/test/render";

import { reportPeriod } from "./report-year";
import { useAnnualReport } from "./use-annual-report";

const mocks = vi.hoisted(() => ({
  calculatePerformanceSummary: vi.fn(),
  calculatePerformanceSummaries: vi.fn(() => Promise.resolve({})),
  useAccounts: vi.fn(() => ({
    accounts: [{ id: "a", name: "Broker" }],
    isLoading: false,
    isError: false,
  })),
  useNetWorthHistory: vi.fn(() => ({ data: undefined, isLoading: false, isError: false })),
}));

const { idle } = vi.hoisted(() => ({
  idle: () => ({ data: undefined, isLoading: false, isError: false }),
}));

vi.mock("@/adapters", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/adapters")>()),
  calculatePerformanceSummary: mocks.calculatePerformanceSummary,
  calculatePerformanceSummaries: mocks.calculatePerformanceSummaries,
  getGoals: vi.fn(() => Promise.resolve([])),
  getIncomeSummary: vi.fn(() => Promise.resolve([])),
  getIncomeForecast: vi.fn(() => Promise.resolve(undefined)),
}));
vi.mock("@/hooks/use-accounts", () => ({ useAccounts: mocks.useAccounts }));
vi.mock("@/hooks/use-alternative-assets", () => ({
  useNetWorthHistory: mocks.useNetWorthHistory,
  useNetWorth: idle,
}));
vi.mock("@/features/envelopes/use-envelope-fiscal", () => ({ useEnvelopeFiscal: idle }));
vi.mock("@/features/financial-profile/hooks/use-financial-profile", () => ({
  useDebtRatio: idle,
}));
vi.mock("@/features/spending/hooks/use-spending-settings", () => ({
  useSpendingSettings: () => ({ isEnabled: false, isLoading: false, error: null }),
}));
vi.mock("@/features/spending/hooks/use-spending-report", () => ({ useSpendingReport: idle }));
vi.mock("@/features/treasury/hooks/use-treasury-report", () => ({ useTreasuryReport: idle }));
vi.mock("@/hooks/use-look-through-exposure", () => ({
  useLookThroughExposure: () => ({ exposure: undefined, isLoading: false, isError: false }),
}));
vi.mock("@/hooks/use-taxonomies", () => ({ useTaxonomy: idle }));

function wrapper({ children }: { children: ReactNode }) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return <QueryClientProvider client={client}>{children}</QueryClientProvider>;
}

describe("useAnnualReport", () => {
  it("reads valuations from the previous December 31, and each account only after the total", async () => {
    let resolveTotal: (value: PerformanceResult) => void = () => undefined;
    mocks.calculatePerformanceSummary.mockReturnValue(
      new Promise<PerformanceResult>((resolve) => {
        resolveTotal = resolve;
      }),
    );
    renderHook(
      () =>
        useAnnualReport({
          period: reportPeriod(2025, "2026-12-19"),
          currency: "EUR",
          timezone: "UTC",
        }),
      { wrapper },
    );

    // La clôture d'une année est l'ouverture de la suivante.
    expect(mocks.useNetWorthHistory).toHaveBeenCalledWith({
      startDate: "2024-12-31",
      endDate: "2025-12-31",
    });
    await waitFor(() =>
      expect(mocks.calculatePerformanceSummary).toHaveBeenCalledWith(
        expect.objectContaining({ startDate: "2024-12-31", endDate: "2025-12-31" }),
      ),
    );
    // Seulement les comptes qui ont une performance, sans les archivés.
    expect(mocks.useAccounts).toHaveBeenCalledWith({
      accountPurpose: "performance",
      filterActive: false,
    });
    // Le Pi calcule le total d'abord ; le lot par compte attend.
    expect(mocks.calculatePerformanceSummaries).not.toHaveBeenCalled();

    resolveTotal({ dataQuality: { status: "noData" } } as PerformanceResult);
    await waitFor(() =>
      expect(mocks.calculatePerformanceSummaries).toHaveBeenCalledWith(
        [{ accountIds: ["a"] }],
        "2024-12-31",
        "2025-12-31",
      ),
    );
  });
});
