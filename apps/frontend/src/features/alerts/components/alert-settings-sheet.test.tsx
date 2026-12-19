import { fireEvent, render, screen } from "@/test/render";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { DEFAULT_ALERT_SETTINGS, type AlertSettings } from "../types";
import { AlertSettingsSheet } from "./alert-settings-sheet";

const mocks = vi.hoisted(() => ({
  saved: undefined as unknown,
  update: vi.fn(),
}));

vi.mock("../hooks/use-alerts", () => ({
  useAlertSettings: () => ({ data: mocks.saved, isLoading: false }),
  useUpdateAlertSettings: () => ({ mutate: mocks.update, isPending: false }),
}));

vi.mock("@/hooks/use-platform", () => ({ useIsMobileViewport: () => false }));

const SAVED: AlertSettings = {
  ...DEFAULT_ALERT_SETTINGS,
  concentration: { enabled: true, percent: 25 },
};

describe("AlertSettingsSheet", () => {
  beforeEach(() => {
    mocks.saved = SAVED;
    mocks.update.mockReset();
  });

  it("saves only once something changed, with the switch and threshold as set", () => {
    render(<AlertSettingsSheet open onOpenChange={vi.fn()} />);
    const save = screen.getByRole("button", { name: "Save" });
    expect(save).toBeDisabled();

    fireEvent.click(screen.getByRole("switch", { name: "Large unusual debit" }));
    const concentration = screen.getByLabelText("Above");
    fireEvent.change(concentration, { target: { value: "30" } });
    fireEvent.blur(concentration);

    expect(save).toBeEnabled();
    fireEvent.click(save);
    const sent = mocks.update.mock.calls[0][0] as AlertSettings;
    expect(sent.largeDebit.enabled).toBe(false);
    expect(sent.concentration.percent).toBe(30);
    expect(sent.lowBalance).toEqual(SAVED.lowBalance);
  });

  it("hides a check's thresholds while it is off", () => {
    mocks.saved = { ...SAVED, staleAccounts: { enabled: false, days: 45 } };
    render(<AlertSettingsSheet open onOpenChange={vi.fn()} />);
    expect(screen.queryByLabelText("After")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("switch", { name: "Account not updated" }));
    expect(screen.getByLabelText("After")).toHaveValue("45");
  });

  it("an empty treasury threshold falls back to the Treasury tab's", () => {
    mocks.saved = { ...SAVED, lowBalance: { enabled: true, horizonDays: 60, threshold: 300 } };
    render(<AlertSettingsSheet open onOpenChange={vi.fn()} />);
    const threshold = screen.getByLabelText("Threshold for everyday accounts");
    fireEvent.change(threshold, { target: { value: "" } });
    fireEvent.blur(threshold);
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect((mocks.update.mock.calls[0][0] as AlertSettings).lowBalance.threshold).toBeNull();
  });

  it("keeps days and months whole numbers", () => {
    render(<AlertSettingsSheet open onOpenChange={vi.fn()} />);
    const horizon = screen.getByLabelText("Horizon");
    fireEvent.change(horizon, { target: { value: "45.6" } });
    fireEvent.blur(horizon);
    expect(horizon).toHaveValue("46");
    const months = screen.getByLabelText("Months of history needed");
    fireEvent.change(months, { target: { value: "7.4" } });
    fireEvent.blur(months);
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    const sent = mocks.update.mock.calls[0][0] as AlertSettings;
    expect(sent.lowBalance.horizonDays).toBe(46);
    expect(sent.unusualSpending.minHistoryMonths).toBe(7);
  });

  it("puts the default values back", () => {
    render(<AlertSettingsSheet open onOpenChange={vi.fn()} />);
    fireEvent.click(screen.getByRole("button", { name: "Default values" }));
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(mocks.update.mock.calls[0][0]).toEqual(DEFAULT_ALERT_SETTINGS);
  });
});
