// Échelles des graphiques du bilan.

/** Graduations « rondes » entre min et max (1, 2, 2,5 ou 5 × 10ⁿ). */
export function niceTicks(min: number, max: number, count = 4): number[] {
  if (!Number.isFinite(min) || !Number.isFinite(max)) return [0];
  if (min === max) {
    const pad = Math.abs(min) * 0.1 || 1;
    min -= pad;
    max += pad;
  }
  const raw = (max - min) / count;
  const magnitude = 10 ** Math.floor(Math.log10(raw));
  const step =
    [1, 2, 2.5, 5, 10].map((m) => m * magnitude).find((candidate) => candidate >= raw) ??
    10 * magnitude;
  const first = Math.floor(min / step) * step;
  const ticks: number[] = [];
  for (let value = first; value <= max + step * 0.5; value += step) {
    ticks.push(Math.round(value / step) * step);
    if (ticks.length > 12) break;
  }
  if (ticks[ticks.length - 1] < max) ticks.push(ticks[ticks.length - 1] + step);
  return ticks;
}

/**
 * Un rectangle écrit en chemin : la feuille d'impression de l'application force
 * `height: auto !important` sur tout `#root *`, ce qui effacerait un `<rect>` à l'impression.
 * `topOnly` arrondit le seul bout de la donnée, la base reste droite.
 */
export function boxPath(x: number, y: number, w: number, h: number, r = 0, topOnly = false) {
  if (w <= 0 || h <= 0) return "";
  const k = Math.max(0, Math.min(r, w / 2, h / 2));
  const b = topOnly ? 0 : k;
  const n = (v: number) => Number(v.toFixed(2));
  return [
    `M${n(x + k)},${n(y)}`,
    `H${n(x + w - k)}`,
    k ? `A${k},${k} 0 0 1 ${n(x + w)},${n(y + k)}` : "",
    `V${n(y + h - b)}`,
    b ? `A${b},${b} 0 0 1 ${n(x + w - b)},${n(y + h)}` : "",
    `H${n(x + b)}`,
    b ? `A${b},${b} 0 0 1 ${n(x)},${n(y + h - b)}` : "",
    `V${n(y + k)}`,
    k ? `A${k},${k} 0 0 1 ${n(x + k)},${n(y)}` : "",
    "Z",
  ].join("");
}
