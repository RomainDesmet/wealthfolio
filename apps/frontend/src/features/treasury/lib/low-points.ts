/** A month's lowest balance and how many of its days ran low. */
export interface MonthLowPoint {
  /** YYYY-MM */
  month: string;
  lowest: number;
  /** YYYY-MM-DD */
  lowestDate: string;
  daysBelowZero: number;
  /** Days under the threshold; 0 without one. */
  daysBelowThreshold: number;
  /** Days of the month in the data. */
  days: number;
}

/** Each month's lowest day-end balance and its days under zero and under `threshold`. */
export function monthLowPoints(
  dates: string[],
  balances: number[],
  threshold: number | null,
): MonthLowPoint[] {
  const months: MonthLowPoint[] = [];
  dates.forEach((date, i) => {
    const balance = balances[i] ?? 0;
    const month = date.slice(0, 7);
    let current = months.at(-1);
    if (!current || current.month !== month) {
      current = {
        month,
        lowest: balance,
        lowestDate: date,
        daysBelowZero: 0,
        daysBelowThreshold: 0,
        days: 0,
      };
      months.push(current);
    }
    current.days += 1;
    if (balance < current.lowest) {
      current.lowest = balance;
      current.lowestDate = date;
    }
    if (balance < 0) current.daysBelowZero += 1;
    if (threshold !== null && balance < threshold) current.daysBelowThreshold += 1;
  });
  return months;
}

/** The balance on a day of the month, against the month's opening, over the months seen. */
export interface DayProfilePoint {
  /** 1 to 31 */
  day: number;
  /** Mean change since the end of the previous month. */
  average: number;
  /** The middle half of the months fall between these (first and third quartiles). */
  low: number;
  high: number;
  /** How many months have that day. */
  months: number;
}

export interface TypicalMonth {
  points: DayProfilePoint[];
  /** The months averaged: those whose first day is in the data. */
  months: number;
  /** The day of the month where the balance is lowest on average. */
  deepestDay: number | null;
  /** The day of the month where it is highest on average (often payday). */
  highestDay: number | null;
}

/**
 * How the balance moves through a month, on average: each day's balance less the balance
 * at the end of the month before, over the months whose first day is in the data (the
 * first month of the data has no day before; its own first day stands in).
 */
export function typicalMonth(dates: string[], balances: number[]): TypicalMonth {
  const changes = new Map<number, number[]>();
  const months = new Set<string>();
  let reference: number | null = null;
  let referenceMonth: string | null = null;
  dates.forEach((date, i) => {
    const month = date.slice(0, 7);
    const day = Number(date.slice(8, 10));
    const balance = balances[i] ?? 0;
    if (month !== referenceMonth) {
      referenceMonth = month;
      reference = day === 1 ? (i > 0 ? (balances[i - 1] ?? balance) : balance) : null;
    }
    if (reference === null) return;
    months.add(month);
    const seen = changes.get(day);
    if (seen) seen.push(balance - reference);
    else changes.set(day, [balance - reference]);
  });
  const points = [...changes.entries()]
    .sort(([a], [b]) => a - b)
    .map(([day, seen]) => ({
      day,
      average: seen.reduce((sum, change) => sum + change, 0) / seen.length,
      low: quantile(seen, 0.25),
      high: quantile(seen, 0.75),
      months: seen.length,
    }));
  const pick = (better: (a: number, b: number) => boolean) =>
    points.reduce<DayProfilePoint | null>(
      (best, point) => (best === null || better(point.average, best.average) ? point : best),
      null,
    )?.day ?? null;
  return {
    points,
    months: months.size,
    deepestDay: pick((a, b) => a < b),
    highestDay: pick((a, b) => a > b),
  };
}

/** The `q` quantile of `values`, linearly interpolated between the closest ranks. */
function quantile(values: number[], q: number): number {
  const sorted = [...values].sort((a, b) => a - b);
  const position = (sorted.length - 1) * q;
  const below = Math.floor(position);
  const above = Math.ceil(position);
  return sorted[below] + (sorted[above] - sorted[below]) * (position - below);
}
