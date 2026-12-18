import { describe, expect, it } from "vitest";

import {
  hexToHsv,
  hexToRgb,
  hsvToHex,
  hsvToRgb,
  isLightColor,
  normalizeHex,
  rgbToHex,
  rgbToHsv,
} from "./color";

describe("normalizeHex", () => {
  it("reads 3 and 6 digits, with or without #, in any case", () => {
    expect(normalizeHex("#C44A73")).toBe("#c44a73");
    expect(normalizeHex("c44a73")).toBe("#c44a73");
    expect(normalizeHex("#fA0")).toBe("#ffaa00");
    expect(normalizeHex("  #abc  ")).toBe("#aabbcc");
  });

  it("refuses what is not a colour", () => {
    expect(normalizeHex("#12ab")).toBeNull();
    expect(normalizeHex("#ggg")).toBeNull();
    expect(normalizeHex("")).toBeNull();
    expect(normalizeHex(undefined)).toBeNull();
  });
});

describe("conversions", () => {
  it("goes between hex and RGB", () => {
    expect(hexToRgb("#c44a73")).toEqual({ r: 196, g: 74, b: 115 });
    expect(rgbToHex({ r: 196, g: 74, b: 115 })).toBe("#c44a73");
    expect(rgbToHex({ r: 300, g: -4, b: 15.6 })).toBe("#ff0010");
  });

  it("puts the primaries and greys where the picker expects them", () => {
    expect(rgbToHsv({ r: 255, g: 0, b: 0 })).toEqual({ h: 0, s: 1, v: 1 });
    expect(rgbToHsv({ r: 0, g: 255, b: 0 })).toEqual({ h: 120, s: 1, v: 1 });
    expect(rgbToHsv({ r: 0, g: 0, b: 255 })).toEqual({ h: 240, s: 1, v: 1 });
    expect(rgbToHsv({ r: 128, g: 128, b: 128 }).s).toBe(0);
    expect(hsvToRgb({ h: 60, s: 1, v: 1 })).toEqual({ r: 255, g: 255, b: 0 });
    expect(hsvToRgb({ h: 200, s: 0, v: 0 })).toEqual({ r: 0, g: 0, b: 0 });
  });

  it("gives every suggested tone back unchanged after a round trip through HSV", () => {
    for (const hex of ["#c44a73", "#d56d4d", "#d1ab39", "#64a067", "#4f9a92", "#a0abb0"]) {
      const hsv = hexToHsv(hex);
      expect(hsv).not.toBeNull();
      expect(hsvToHex(hsv!)).toBe(hex);
    }
  });

  it("round-trips the whole RGB cube on a coarse grid", () => {
    for (let r = 0; r <= 255; r += 17) {
      for (let g = 0; g <= 255; g += 17) {
        for (let b = 0; b <= 255; b += 17) {
          expect(hsvToRgb(rgbToHsv({ r, g, b }))).toEqual({ r, g, b });
        }
      }
    }
  });
});

describe("isLightColor", () => {
  it("tells light tones from dark ones", () => {
    expect(isLightColor("#ffffff")).toBe(true);
    expect(isLightColor("#d1ab39")).toBe(true);
    expect(isLightColor("#000000")).toBe(false);
    expect(isLightColor("#1e40af")).toBe(false);
  });
});
