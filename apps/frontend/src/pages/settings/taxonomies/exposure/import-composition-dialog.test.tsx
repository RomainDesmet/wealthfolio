import { fireEvent, render, screen, waitFor } from "@/test/render";
import type { AssetExposure } from "@/lib/types";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ImportCompositionDialog } from "./import-composition-dialog";

const mutateAsync = vi.hoisted(() => vi.fn());
vi.mock("@/hooks/use-taxonomies", () => ({
  useReplaceAssetTaxonomyAssignments: () => ({ mutateAsync, isPending: false }),
  useTaxonomy: () => ({
    data: { categories: [{ id: "country_US" }, { id: "country_JP" }] },
  }),
}));
const toast = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn() }));
vi.mock("sonner", () => ({ toast }));

const coverage = { covered: 0, categories: 0, sources: [], asOf: null };
const fund: AssetExposure = {
  assetId: "fund-1",
  symbol: "WRLD",
  name: "World fund",
  kind: "fund",
  value: 1000,
  countries: coverage,
  sectors: coverage,
};

beforeEach(() => {
  toast.success.mockReset();
  toast.error.mockReset();
  mutateAsync.mockReset();
  mutateAsync.mockResolvedValue([]);
});

describe("ImportCompositionDialog", () => {
  it("previews a pasted breakdown and saves countries and sectors with their date", async () => {
    render(<ImportCompositionDialog asset={fund} open onOpenChange={vi.fn()} />);
    fireEvent.click(screen.getByRole("button", { name: "Paste" }));
    fireEvent.change(screen.getByRole("textbox"), {
      target: {
        value: [
          "Countries as of 30/11/2026",
          "United States 70%",
          "Japan 10%",
          "Atlantis 5%",
          "Others 15%",
          "",
          "Information Technology 60%",
          "Financials 40%",
        ].join("\n"),
      },
    });

    // Atlantis and "Others" are not recognised: 80 % of the countries are. Both stay with the
    // countries they were listed with, the larger share named first.
    expect(await screen.findByText("80.0% recognised")).toBeInTheDocument();
    expect(
      screen.getByText(/Not recognised, left uncovered: 20.0% \(Others, Atlantis\)/),
    ).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(mutateAsync).toHaveBeenCalledTimes(2));
    expect(mutateAsync.mock.calls[0][0]).toEqual({
      assetId: "fund-1",
      taxonomyId: "regions",
      assignments: [
        {
          assetId: "fund-1",
          taxonomyId: "regions",
          categoryId: "country_US",
          weight: 7000,
          source: "import",
          asOf: "2026-11-30",
        },
        {
          assetId: "fund-1",
          taxonomyId: "regions",
          categoryId: "country_JP",
          weight: 1000,
          source: "import",
          asOf: "2026-11-30",
        },
      ],
    });
    expect(mutateAsync.mock.calls[1][0].taxonomyId).toBe("industries_gics");
    expect(
      mutateAsync.mock.calls[1][0].assignments.map((row: { weight: number }) => row.weight),
    ).toEqual([6000, 4000]);
  });

  it("saves only the ticked dimension", async () => {
    render(<ImportCompositionDialog asset={fund} open onOpenChange={vi.fn()} />);
    fireEvent.click(screen.getByRole("button", { name: "Paste" }));
    fireEvent.change(screen.getByRole("textbox"), {
      target: { value: "United States 90%\nJapan 10%\nHealth Care 100%" },
    });
    fireEvent.click(await screen.findByRole("checkbox", { name: /Sectors/ }));
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(mutateAsync).toHaveBeenCalledTimes(1));
    expect(mutateAsync.mock.calls[0][0].taxonomyId).toBe("regions");
  });

  it("says which part was saved when the second save fails", async () => {
    mutateAsync.mockResolvedValueOnce([]).mockRejectedValueOnce(new Error("disk full"));
    const onOpenChange = vi.fn();
    render(<ImportCompositionDialog asset={fund} open onOpenChange={onOpenChange} />);
    fireEvent.click(screen.getByRole("button", { name: "Paste" }));
    fireEvent.change(screen.getByRole("textbox"), {
      target: { value: "United States 90%\nJapan 10%\nHealth Care 100%" },
    });
    await screen.findByRole("checkbox", { name: /Sectors/ });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));

    await waitFor(() => expect(toast.error).toHaveBeenCalledTimes(1));
    expect(toast.error.mock.calls[0][0]).toBe(
      "Saved: Countries. The rest could not be saved; it is still ticked, try again.",
    );
    expect(toast.error.mock.calls[0][1]).toEqual({ description: "disk full" });
    expect(onOpenChange).not.toHaveBeenCalledWith(false);
    // Only the failed part stays ticked for the retry.
    expect(screen.getByRole("checkbox", { name: /Countries/ })).not.toBeChecked();
    expect(screen.getByRole("checkbox", { name: /Sectors/ })).toBeChecked();
  }, 20_000);
});
