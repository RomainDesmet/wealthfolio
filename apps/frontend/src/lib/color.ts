/**
 * Colour conversions for the colour picker: hex as stored (`#rrggbb`), RGB for the
 * number fields, HSV for the picking area (saturation × brightness) and hue slider.
 */

export interface Rgb {
  r: number;
  g: number;
  b: number;
}

/** Hue in degrees [0, 360), saturation and value in [0, 1]. */
export interface Hsv {
  h: number;
  s: number;
  v: number;
}

/**
 * Soft tones that sit well beside the built-in spending categories: offered as
 * one-click suggestions under the colour picker, and used as the default of a new colour.
 */
export const SUGGESTED_COLORS: readonly string[] = [
  "#c44a73",
  "#d56d4d",
  "#d1ab39",
  "#64a067",
  "#4f9a92",
  "#55aad0",
  "#4c93cc",
  "#747db0",
  "#a167ab",
  "#a0abb0",
];

const HEX_PATTERN = /^#?([0-9a-f]{3}|[0-9a-f]{6})$/i;

const clamp = (n: number, min: number, max: number) => Math.min(max, Math.max(min, n));

/**
 * A hex colour typed or stored, with or without `#`, in 3 or 6 digits, as
 * `#rrggbb` in lower case; `null` when it is not a colour.
 */
export function normalizeHex(input: string | null | undefined): string | null {
  const match = HEX_PATTERN.exec((input ?? "").trim());
  if (!match) return null;
  let digits = match[1].toLowerCase();
  if (digits.length === 3) digits = [...digits].map((d) => d + d).join("");
  return `#${digits}`;
}

export function hexToRgb(hex: string): Rgb | null {
  const normalized = normalizeHex(hex);
  if (!normalized) return null;
  const n = Number.parseInt(normalized.slice(1), 16);
  return { r: (n >> 16) & 0xff, g: (n >> 8) & 0xff, b: n & 0xff };
}

export function rgbToHex({ r, g, b }: Rgb): string {
  const part = (c: number) =>
    Math.round(clamp(c, 0, 255))
      .toString(16)
      .padStart(2, "0");
  return `#${part(r)}${part(g)}${part(b)}`;
}

export function rgbToHsv({ r, g, b }: Rgb): Hsv {
  const rn = r / 255;
  const gn = g / 255;
  const bn = b / 255;
  const max = Math.max(rn, gn, bn);
  const delta = max - Math.min(rn, gn, bn);
  let h = 0;
  if (delta > 0) {
    if (max === rn) h = ((gn - bn) / delta) % 6;
    else if (max === gn) h = (bn - rn) / delta + 2;
    else h = (rn - gn) / delta + 4;
    h *= 60;
    if (h < 0) h += 360;
  }
  return { h, s: max === 0 ? 0 : delta / max, v: max };
}

export function hsvToRgb({ h, s, v }: Hsv): Rgb {
  const hue = ((h % 360) + 360) % 360;
  const sat = clamp(s, 0, 1);
  const val = clamp(v, 0, 1);
  const channel = (n: number) => {
    const k = (n + hue / 60) % 6;
    return Math.round((val - val * sat * Math.max(0, Math.min(k, 4 - k, 1))) * 255);
  };
  return { r: channel(5), g: channel(3), b: channel(1) };
}

export const hexToHsv = (hex: string): Hsv | null => {
  const rgb = hexToRgb(hex);
  return rgb ? rgbToHsv(rgb) : null;
};

export const hsvToHex = (hsv: Hsv): string => rgbToHex(hsvToRgb(hsv));

/** Whether dark text reads better than white on this colour (WCAG relative luminance). */
export function isLightColor(hex: string): boolean {
  const rgb = hexToRgb(hex);
  if (!rgb) return true;
  const linear = (c: number) => {
    const n = c / 255;
    return n <= 0.03928 ? n / 12.92 : ((n + 0.055) / 1.055) ** 2.4;
  };
  const luminance = 0.2126 * linear(rgb.r) + 0.7152 * linear(rgb.g) + 0.0722 * linear(rgb.b);
  // Contrast against black beats contrast against white above ~0.179.
  return luminance > 0.179;
}
