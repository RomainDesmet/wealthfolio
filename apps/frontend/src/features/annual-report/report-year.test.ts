import { describe, expect, it } from "vitest";

import { boxPath, niceTicks } from "./report-chart-scale";
import {
  annualReportHref,
  defaultReportYear,
  monthsOfYear,
  parseReportYear,
  reportPeriod,
  resolveReportYear,
  selectableYears,
} from "./report-year";

const TODAY = "2026-12-19";

describe("report year", () => {
  it("defaults to the last complete year", () => {
    expect(defaultReportYear(TODAY)).toBe(2025);
    expect(defaultReportYear("2027-01-02")).toBe(2026);
    expect(defaultReportYear(TODAY, "2019-04-02")).toBe(2025);
  });

  it("defaults to the current year for someone who started this year", () => {
    expect(defaultReportYear(TODAY, "2026-02-01")).toBe(2026);
    expect(selectableYears(TODAY, "2026-02-01")).toEqual([2026]);
  });

  it("keeps the address's year only when it is offered", () => {
    expect(resolveReportYear("2023", TODAY, "2022-03-01")).toBe(2023);
    expect(resolveReportYear("2019", TODAY, "2022-03-01")).toBe(2025);
    expect(resolveReportYear("2025", TODAY, "2026-02-01")).toBe(2026);
    expect(resolveReportYear(null, TODAY, null)).toBe(2025);
  });

  it("opens each year on the previous December 31, the close of the year before", () => {
    expect(reportPeriod(2025, TODAY).openingDate).toBe("2024-12-31");
    expect(reportPeriod(2025, TODAY).startDate).toBe("2025-01-01");
  });

  it("reads the year from the address, between 1970 and the current year", () => {
    expect(parseReportYear("2024", TODAY)).toBe(2024);
    expect(parseReportYear("2026", TODAY)).toBe(2026);
    expect(parseReportYear("2027", TODAY)).toBeNull();
    expect(parseReportYear("1969", TODAY)).toBeNull();
    expect(parseReportYear("24", TODAY)).toBeNull();
    expect(parseReportYear("2024x", TODAY)).toBeNull();
    expect(parseReportYear(null, TODAY)).toBeNull();
  });

  it("stops the current year at today and keeps a past year whole", () => {
    expect(reportPeriod(2026, TODAY)).toEqual({
      year: 2026,
      isCurrent: true,
      startDate: "2026-01-01",
      openingDate: "2025-12-31",
      endDate: TODAY,
      yearEnd: "2026-12-31",
      asOf: TODAY,
    });
    expect(reportPeriod(2025, TODAY)).toMatchObject({
      isCurrent: false,
      startDate: "2025-01-01",
      endDate: "2025-12-31",
    });
    // Le 31 décembre, l'année en cours est complète.
    expect(reportPeriod(2026, "2026-12-31").endDate).toBe("2026-12-31");
  });

  it("offers the years from the first valuation to now, newest first", () => {
    expect(selectableYears(TODAY, "2023-05-02")).toEqual([2026, 2025, 2024, 2023]);
    expect(selectableYears(TODAY, null)).toHaveLength(11);
    expect(selectableYears(TODAY, "2031-01-01")).toEqual([2026]);
  });

  it("builds the report address and the months of a year", () => {
    expect(annualReportHref()).toBe("/report/annual");
    expect(annualReportHref(2025)).toBe("/report/annual?year=2025");
    expect(monthsOfYear(2025)[0]).toBe("2025-01");
    expect(monthsOfYear(2025)[11]).toBe("2025-12");
  });
});

describe("chart scale", () => {
  it("gives round ticks covering the values", () => {
    expect(niceTicks(0, 1000)).toEqual([0, 250, 500, 750, 1000]);
    const ticks = niceTicks(103_000, 151_000);
    expect(ticks[0]).toBeLessThanOrEqual(103_000);
    expect(ticks[ticks.length - 1]).toBeGreaterThanOrEqual(151_000);
    expect(niceTicks(5, 5).length).toBeGreaterThan(1);
  });
});

describe("chart boxes", () => {
  it("draws bars as paths, rounded at the data end only when asked", () => {
    expect(boxPath(0, 0, 10, 20)).toBe("M0,0H10V20H0V0Z");
    expect(boxPath(0, 0, 10, 20, 2, true)).toBe("M2,0H8A2,2 0 0 1 10,2V20H0V2A2,2 0 0 1 2,0Z");
    expect(boxPath(0, 0, 0, 20)).toBe("");
  });
});
