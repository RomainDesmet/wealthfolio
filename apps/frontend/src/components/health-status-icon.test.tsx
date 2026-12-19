import { render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { HealthStatusIndicator } from "./health-status-icon";

const health = vi.hoisted(() => ({
  status: undefined as { issueCounts: Record<string, number> } | undefined,
  alerts: undefined as { counts: { error: number; warning: number; info: number } } | undefined,
}));
vi.mock("@/hooks/use-health", () => ({
  useHealthStatus: () => ({ data: health.status, isLoading: false }),
}));
vi.mock("@/features/alerts/hooks/use-alerts", () => ({
  useAlertsBadge: () => ({ data: health.alerts }),
}));

function renderBadge() {
  return render(
    <MemoryRouter>
      <HealthStatusIndicator />
    </MemoryRouter>,
  );
}

describe("HealthStatusIndicator", () => {
  beforeEach(() => {
    health.status = { issueCounts: {} };
    health.alerts = { counts: { error: 0, warning: 0, info: 0 } };
  });

  it("renders nothing without health issues", () => {
    const { container } = renderBadge();
    expect(container).toBeEmptyDOMElement();
  });

  it("links to Health Center when there are health issues", () => {
    health.status = { issueCounts: { ERROR: 2 } };
    renderBadge();
    expect(screen.getByRole("link")).toHaveAttribute("href", "/health");
  });

  it("takes the colour of the most severe issue", () => {
    health.status = { issueCounts: { WARNING: 1, CRITICAL: 1 } };
    renderBadge();
    expect(screen.getByRole("link")).toHaveClass("text-destructive-subtle-foreground");
  });

  it("carries the alerts' count when there are only alerts", () => {
    health.alerts = { counts: { error: 0, warning: 2, info: 1 } };
    renderBadge();
    const link = screen.getByRole("link");
    expect(link).toHaveAttribute("href", "/health");
    expect(link).toHaveAccessibleName(/Worth watching: 2, For information: 1/);
    expect(link).toHaveClass("text-warning-subtle-foreground");
  });

  it("takes the colour of an alert more severe than the issues", () => {
    health.status = { issueCounts: { INFO: 1 } };
    health.alerts = { counts: { error: 1, warning: 0, info: 0 } };
    renderBadge();
    expect(screen.getByRole("link")).toHaveClass("text-destructive-subtle-foreground");
  });
});
