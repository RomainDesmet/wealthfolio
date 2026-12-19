import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import userEvent from "@testing-library/user-event";

import { render, renderHook, screen } from "@/test/render";
import { findTooltip } from "@/test/tooltip";

import { fiscalOverview } from "./fiscal-fixtures.test-data";
import { NetWorthTaxToggle } from "./net-worth-tax-toggle";
import { useNetWorthTaxView } from "./use-envelope-fiscal";

const getEnvelopeFiscalOverview = vi.hoisted(() => vi.fn());

vi.mock("@/adapters", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/adapters")>()),
  getEnvelopeFiscalOverview,
}));

function wrapper() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={client}>{children}</QueryClientProvider>
  );
}

beforeEach(() => {
  localStorage.clear();
  getEnvelopeFiscalOverview.mockReset();
  getEnvelopeFiscalOverview.mockResolvedValue(fiscalOverview);
});

describe("useNetWorthTaxView", () => {
  it("gives the latent tax in the net worth's currency and remembers the view", async () => {
    const { result } = renderHook(() => useNetWorthTaxView("EUR"), { wrapper: wrapper() });
    await waitFor(() => expect(result.current.latentTax).toBe(3372));
    expect(result.current.view).toBe("BEFORE");
    act(() => result.current.setView("AFTER"));
    expect(result.current.view).toBe("AFTER");
  });

  it("offers nothing when the currencies differ or nothing is latent", async () => {
    const other = renderHook(() => useNetWorthTaxView("USD"), { wrapper: wrapper() });
    await waitFor(() => expect(getEnvelopeFiscalOverview).toHaveBeenCalled());
    expect(other.result.current.latentTax).toBeNull();

    getEnvelopeFiscalOverview.mockResolvedValue({ ...fiscalOverview, latentTaxBase: null });
    const none = renderHook(() => useNetWorthTaxView("EUR"), { wrapper: wrapper() });
    await waitFor(() => expect(getEnvelopeFiscalOverview).toHaveBeenCalledTimes(2));
    expect(none.result.current.latentTax).toBeNull();
    expect(none.result.current.view).toBe("BEFORE");
  });
});

describe("NetWorthTaxToggle", () => {
  it("says what is deducted after tax", () => {
    const onChange = vi.fn();
    render(<NetWorthTaxToggle view="AFTER" onChange={onChange} latentTax={3372} currency="EUR" />);
    expect(screen.getByRole("button", { name: "After latent tax" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    expect(screen.getByText("€3,372.00")).toBeInTheDocument();
    screen.getByRole("button", { name: "Before tax" }).click();
    expect(onChange).toHaveBeenCalledWith("BEFORE");
  });

  it("says the chart and the period's change stay before tax", async () => {
    const user = userEvent.setup();
    render(<NetWorthTaxToggle view="AFTER" onChange={vi.fn()} latentTax={3372} currency="EUR" />);
    await user.hover(screen.getByText("Latent tax deducted:"));
    const tooltip = await findTooltip();
    expect(tooltip).toHaveTextContent("the chart and the change over the period stay before tax");
  });
});
