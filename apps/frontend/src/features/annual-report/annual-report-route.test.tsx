import { MemoryRouter, Route, Routes } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { render, screen } from "@/test/render";

import { AnnualReportRoute } from "./annual-report-route";

const state = vi.hoisted(() => ({
  onboardingCompleted: true,
  listeners: 0,
}));

vi.mock("@/lib/settings-provider", () => ({
  useSettingsContext: () => ({ settings: { onboardingCompleted: state.onboardingCompleted } }),
}));
vi.mock("@/use-global-event-listener", () => ({
  default: () => {
    state.listeners += 1;
    return true;
  },
}));
vi.mock("./annual-report-page", () => ({
  default: function BrokenReport(): never {
    throw new Error("report failed");
  },
}));

function renderRoute() {
  return render(
    <MemoryRouter initialEntries={["/report/annual"]}>
      <Routes>
        <Route path="/report/annual" element={<AnnualReportRoute />} />
        <Route path="/onboarding" element={<p>Onboarding</p>} />
      </Routes>
    </MemoryRouter>,
  );
}

beforeEach(() => {
  state.onboardingCompleted = true;
  state.listeners = 0;
});

describe("AnnualReportRoute", () => {
  it("sends an unfinished setup to the onboarding, like the app shell", () => {
    state.onboardingCompleted = false;
    renderRoute();
    expect(screen.getByText("Onboarding")).toBeInTheDocument();
  });

  it("listens to the server's events and keeps a failing report inside its error page", async () => {
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    renderRoute();
    expect(state.listeners).toBeGreaterThan(0);
    expect(await screen.findByRole("alert")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /dashboard/i })).toBeInTheDocument();
  });
});
