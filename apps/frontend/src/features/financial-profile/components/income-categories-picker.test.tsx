import { fireEvent, render, screen } from "@/test/render";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { IncomeCategoriesPicker } from "./income-categories-picker";

const mutate = vi.fn();
let excluded: string[] = [];

vi.mock("@/features/treasury/hooks/use-treasury-settings", () => ({
  useTreasurySettings: () => ({
    settings: {
      liquidityLevels: {},
      lowBalanceThreshold: null,
      dismissedRecurrences: [],
      debtRatioExcludedIncome: excluded,
    },
  }),
  useUpdateTreasurySettings: () => ({ mutate, isPending: false }),
}));

const category = (id: string, name: string, parentId: string | null, sortOrder: number) => ({
  id,
  taxonomyId: "income_sources",
  parentId,
  name,
  key: id,
  color: "#000",
  description: null,
  sortOrder,
  createdAt: "",
  updatedAt: "",
});

vi.mock("@/hooks/use-taxonomies", () => ({
  useTaxonomy: () => ({
    data: {
      categories: [
        category("employment", "Employment", null, 1),
        category("salary", "Salary", "employment", 1),
        category("other", "Other Income", null, 2),
        category("refunds", "Refunds", "other", 1),
      ],
    },
  }),
}));

beforeEach(() => {
  mutate.mockReset();
  excluded = [];
});

describe("IncomeCategoriesPicker", () => {
  it("counts every income by default and leaves out the one unticked", async () => {
    render(<IncomeCategoriesPicker />);
    const trigger = screen.getByTestId("income-categories-trigger");
    expect(trigger).toHaveTextContent("Income counted: all");
    fireEvent.click(trigger);
    const refunds = await screen.findByRole("checkbox", { name: "Refunds" });
    expect(refunds).toBeChecked();
    fireEvent.click(refunds);
    expect(mutate).toHaveBeenCalledWith({ debtRatioExcludedIncome: ["refunds"] });
  });

  it("names what is left out, and greys the subcategories of a parent left out", async () => {
    excluded = ["other", "__uncategorized__"];
    render(<IncomeCategoriesPicker />);
    const trigger = screen.getByTestId("income-categories-trigger");
    expect(trigger).toHaveTextContent("Income counted: all but Other Income, Uncategorized");
    fireEvent.click(trigger);
    const refunds = await screen.findByRole("checkbox", { name: "Refunds" });
    expect(refunds).not.toBeChecked();
    expect(refunds).toHaveAttribute("aria-disabled", "true");
    fireEvent.click(screen.getByRole("checkbox", { name: "Uncategorized" }));
    expect(mutate).toHaveBeenCalledWith({ debtRatioExcludedIncome: ["other"] });
  });
});
