/**
 * Turns an issuer's fund composition into country and sector weights.
 *
 * Two shapes are understood, whatever the issuer:
 * - a holdings file (one line per security, as fund issuers publish them): a
 *   header row with a weight column and a country and/or sector column, anywhere in the first
 *   rows; the weights are summed per country and per sector;
 * - a breakdown (the "countries" and "sectors" tables of a product page or factsheet, copied as
 *   text or saved as a two-column file): each line is a name and a percentage, sorted into
 *   countries or sectors by recognising the name.
 *
 * Cash, money-market and derivative lines are left out and the rest is spread over the remaining
 * weight. Names that are recognised as neither stay "not recognised": their weight is left
 * uncovered rather than guessed.
 */

import { isCashOrDerivative, normalizeName, resolveCountryCode, resolveSectorId } from "./names";
import { readSpreadsheet, SpreadsheetError, type Grid } from "./spreadsheet";

export type CompositionDimension = "countries" | "sectors";

export interface CompositionWeight {
  /** ISO country code ("US") or GICS sector id ("45"). */
  key: string;
  /** Name as the file spells it (first spelling met). */
  label: string;
  /** Share of the fund, 0–100. */
  percent: number;
}

export interface UnmatchedWeight {
  label: string;
  percent: number;
  dimension: CompositionDimension | "unknown";
}

export interface CompositionBreakdown {
  /** Recognised weights, largest first, as a share of the fund (cash and derivatives left out). */
  weights: CompositionWeight[];
  /** Lines whose name was not recognised; their weight stays uncovered. */
  unmatched: UnmatchedWeight[];
  /** Weight of the cash and derivative lines that were left out, in % of the file's total. */
  excludedPercent: number;
}

export interface CompositionParseResult {
  shape: "holdings" | "breakdown";
  countries: CompositionBreakdown;
  sectors: CompositionBreakdown;
  /** Composition date found in the file (YYYY-MM-DD). */
  asOf: string | null;
  /** Number of lines read. */
  lines: number;
}

export class CompositionParseError extends Error {
  constructor(
    readonly code: "empty" | "no-table" | "legacy-excel" | "unreadable",
    message?: string,
  ) {
    super(message ?? code);
  }
}

const MONTHS: Record<string, number> = {
  jan: 1,
  janv: 1,
  janvier: 1,
  january: 1,
  feb: 2,
  fev: 2,
  fevr: 2,
  fevrier: 2,
  february: 2,
  mar: 3,
  mars: 3,
  march: 3,
  apr: 4,
  avr: 4,
  avril: 4,
  april: 4,
  may: 5,
  mai: 5,
  jun: 6,
  juin: 6,
  june: 6,
  jul: 7,
  juil: 7,
  juillet: 7,
  july: 7,
  aug: 8,
  aou: 8,
  aout: 8,
  august: 8,
  sep: 9,
  sept: 9,
  septembre: 9,
  september: 9,
  oct: 10,
  octobre: 10,
  october: 10,
  nov: 11,
  novembre: 11,
  november: 11,
  dec: 12,
  decembre: 12,
  december: 12,
};

function isoDate(year: number, month: number, day: number): string | null {
  if (year < 1990 || year > 2100 || month < 1 || month > 12 || day < 1 || day > 31) return null;
  const date = new Date(Date.UTC(year, month - 1, day));
  if (date.getUTCMonth() !== month - 1) return null;
  return date.toISOString().slice(0, 10);
}

/** A date written in a cell or a line: 2026-12-17, 17/12/2026, 17/Dec/2026, 17 déc. 2026, Dec 17, 2026. */
export function findDate(text: string): string | null {
  const iso = /(\d{4})-(\d{2})-(\d{2})/.exec(text);
  if (iso) return isoDate(Number(iso[1]), Number(iso[2]), Number(iso[3]));
  const numeric = /\b(\d{1,2})[/.-](\d{1,2})[/.-](\d{4})\b/.exec(text);
  if (numeric) return isoDate(Number(numeric[3]), Number(numeric[2]), Number(numeric[1]));
  const folded = normalizeName(text);
  const dayMonthYear = /\b(\d{1,2}) ([a-z]+) (\d{4})\b/.exec(folded);
  if (dayMonthYear && MONTHS[dayMonthYear[2]]) {
    return isoDate(Number(dayMonthYear[3]), MONTHS[dayMonthYear[2]], Number(dayMonthYear[1]));
  }
  const monthDayYear = /\b([a-z]+) (\d{1,2}) (\d{4})\b/.exec(folded);
  if (monthDayYear && MONTHS[monthDayYear[1]]) {
    return isoDate(Number(monthDayYear[3]), MONTHS[monthDayYear[1]], Number(monthDayYear[2]));
  }
  return null;
}

/** Excel stores dates as days since 1899-12-30. */
function excelSerialDate(value: string): string | null {
  if (!/^\d{5}(\.\d+)?$/.test(value.trim())) return null;
  const serial = Math.floor(Number(value));
  if (serial < 32_874 || serial > 73_051) return null; // 1990–2099
  const date = new Date(Date.UTC(1899, 11, 30) + serial * 86_400_000);
  return date.toISOString().slice(0, 10);
}

/** A weight as issuers write it: "5.66", "5,66 %", "0,0566", "12.5%". `null` if not a number. */
export function parseWeight(raw: string): number | null {
  let value = raw.replace(/[\s  %]/g, "");
  if (!value || !/^[-+]?[\d.,]+$/.test(value)) return null;
  const lastComma = value.lastIndexOf(",");
  const lastDot = value.lastIndexOf(".");
  if (lastComma >= 0 && lastDot >= 0) {
    // The later separator is the decimal one, the other groups thousands.
    value =
      lastComma > lastDot ? value.replace(/\./g, "").replace(",", ".") : value.replace(/,/g, "");
  } else if (lastComma >= 0) {
    value = value.replace(",", ".");
  }
  const number = Number(value);
  return Number.isFinite(number) ? number : null;
}

type Column = "weight" | "country" | "sector" | "assetClass" | "date" | "name";

function classifyHeader(raw: string): { column: Column; rank: number } | null {
  const key = normalizeName(raw);
  if (!key) return null;
  if (
    /\b(weight|weighting|poids|ponderation|allocation)\b/.test(key) ||
    /% (of|de|du|actif|net)/.test(raw.toLowerCase()) ||
    /\bactif net\b/.test(key)
  ) {
    if (/notional|nominal|market value|valeur de marche/.test(key)) return null;
    return { column: "weight", rank: /%|percent|pourcent/.test(raw.toLowerCase()) ? 0 : 1 };
  }
  if (/\b(country of risk|pays de risque|risk country)\b/.test(key))
    return { column: "country", rank: 0 };
  if (
    /\b(country|pays|land|pais|paese)\b/.test(key) &&
    !/\b(exchange|bourse|currency|devise|incorporation)\b/.test(key)
  ) {
    return { column: "country", rank: 1 };
  }
  if (
    key === "location" ||
    key === "location of risk" ||
    key === "geographie" ||
    key === "zone geographique"
  ) {
    return { column: "country", rank: 2 };
  }
  if (
    /\b(sector|secteur|sektor|sectorielle?|industry classification|gics)\b/.test(key) &&
    !/\b(sub|sous|group)\b/.test(key)
  ) {
    return {
      column: "sector",
      rank: /gics sector|secteur gics|^sector$|^secteur$/.test(key) ? 0 : 1,
    };
  }
  if (/\b(asset class|classe d actifs?|type d actif|asset type|instrument type)\b/.test(key)) {
    return { column: "assetClass", rank: 0 };
  }
  if (/^(date|as of|as of date|date de valeur|date de reference)$/.test(key))
    return { column: "date", rank: 0 };
  if (/^(name|nom|security name|libelle|issuer|emetteur|holding|denomination)$/.test(key)) {
    return { column: "name", rank: 0 };
  }
  return null;
}

interface Header {
  row: number;
  columns: Partial<Record<Column, number>>;
}

/** The first row that names a weight column and a country or sector column. */
function findHeader(rows: Grid): Header | null {
  const limit = Math.min(rows.length, 60);
  for (let row = 0; row < limit; row += 1) {
    const best: Partial<Record<Column, { index: number; rank: number }>> = {};
    rows[row].forEach((cell, index) => {
      const match = classifyHeader(cell);
      if (!match) return;
      const current = best[match.column];
      if (!current || match.rank < current.rank) best[match.column] = { index, rank: match.rank };
    });
    if (best.weight && (best.country || best.sector)) {
      const columns: Partial<Record<Column, number>> = {};
      for (const [column, value] of Object.entries(best)) {
        columns[column as Column] = value.index;
      }
      return { row, columns };
    }
  }
  return null;
}

/** Composition date in the rows above the table ("Fund Holdings as of, 17/Dec/2026"). */
function preambleDate(rows: Grid, headerRow: number): string | null {
  for (let row = 0; row < headerRow; row += 1) {
    const cells = rows[row].filter((cell) => cell.trim());
    const line = cells.join(" ");
    const labelled = /date|as of|au |arr[eê]t|valeur|stand/i.test(line);
    const found = findDate(line);
    if (found) return found;
    if (labelled) {
      for (const cell of cells) {
        const serial = excelSerialDate(cell);
        if (serial) return serial;
      }
    }
  }
  return null;
}

interface RawLine {
  label: string;
  value: number;
}

/**
 * Sums raw lines per recognised key and expresses them as a share of the fund. A file whose
 * lines add up to less than 100 % (a top-ten table) leaves the rest uncovered; one adding up to
 * more (rounding, leverage) is scaled down to 100 %.
 */
function toBreakdown(
  lines: RawLine[],
  resolve: (label: string) => string | null,
  scale: number,
  dimension: CompositionDimension,
): CompositionBreakdown {
  let total = 0;
  let excluded = 0;
  const matched = new Map<string, { label: string; value: number }>();
  const unmatched = new Map<string, { label: string; value: number }>();
  for (const line of lines) {
    if (!(line.value > 0)) continue;
    total += line.value;
    if (isCashOrDerivative(line.label)) {
      excluded += line.value;
      continue;
    }
    const key = resolve(line.label);
    const target = key ? matched : unmatched;
    const id = key ?? normalizeName(line.label);
    const existing = target.get(id);
    if (existing) existing.value += line.value;
    else target.set(id, { label: line.label.trim(), value: line.value });
  }
  const totalPercent = total * scale;
  const excludedPercent = excluded * scale;
  const denominator = Math.max(totalPercent, 100) - excludedPercent;
  const share = (value: number) => (denominator > 0 ? ((value * scale) / denominator) * 100 : 0);
  return {
    weights: [...matched.entries()]
      .map(([key, { label, value }]) => ({ key, label, percent: share(value) }))
      .sort((a, b) => b.percent - a.percent),
    unmatched: [...unmatched.values()]
      .map(({ label, value }) => ({ label, percent: share(value), dimension }))
      .sort((a, b) => b.percent - a.percent),
    excludedPercent: totalPercent > 0 ? (excludedPercent / totalPercent) * 100 : 0,
  };
}

/**
 * Weights are percentages unless they are fractions adding up to about one. The sum decides,
 * not the header: a spreadsheet cell formatted as "5.66 %" under a "Weight (%)" header stores
 * 0.0566.
 */
function weightScale(values: number[]): number {
  const sum = values.reduce((total, value) => total + Math.max(value, 0), 0);
  return sum > 0 && sum <= 1.5 ? 100 : 1;
}

/** "Total", "Sous-total", "Sum"…: a line that adds the others up, not a weight. */
export function isTotalLabel(raw: string): boolean {
  return /^(total|totaux|sous total|subtotal|sub total|grand total|sum|somme|summe|gesamt|insgesamt|totale)\b/.test(
    normalizeName(raw),
  );
}

/**
 * A line whose value is the sum of the lines above it, the whole table (about 100 %, or 1 as a
 * fraction): an unlabelled total. Only a whole table: "Japan 5, Canada 5, France 10" must keep
 * France.
 */
function isRunningTotal(value: number, sum: number, rows: number): boolean {
  const whole = Math.abs(sum - 100) <= 1 || Math.abs(sum - 1) <= 0.01;
  return rows >= 2 && whole && Math.abs(value - sum) <= sum * 0.005;
}

function parseHoldings(rows: Grid, header: Header): CompositionParseResult | null {
  const { columns } = header;
  const weightColumn = columns.weight!;
  const countryLines: RawLine[] = [];
  const sectorLines: RawLine[] = [];
  const weights: number[] = [];
  let lines = 0;
  let latestDate: string | null = null;
  let sum = 0;
  for (let row = header.row + 1; row < rows.length; row += 1) {
    const cells = rows[row];
    const value = parseWeight(cells[weightColumn] ?? "");
    if (value === null) continue;
    const assetClass = columns.assetClass !== undefined ? (cells[columns.assetClass] ?? "") : "";
    const sector = columns.sector !== undefined ? (cells[columns.sector] ?? "") : "";
    const country = columns.country !== undefined ? (cells[columns.country] ?? "") : "";
    const name = columns.name !== undefined ? (cells[columns.name] ?? "") : "";
    // A cash or derivative line is not a country nor a sector exposure, whatever it says, and
    // it may say nothing: it is still left out, not counted as uncovered.
    const cashLine = isCashOrDerivative(assetClass) || isCashOrDerivative(sector);
    if (!cashLine && !sector.trim() && !country.trim()) continue;
    // A total line ("Total;100") would double every weight.
    if ([country, sector, name, assetClass].some(isTotalLabel)) continue;
    const recognised = !!resolveCountryCode(country) || !!resolveSectorId(sector);
    if (!cashLine && !recognised && isRunningTotal(value, sum, lines)) continue;
    sum += Math.max(value, 0);
    lines += 1;
    weights.push(value);
    if (columns.country !== undefined) {
      countryLines.push({ label: cashLine ? "cash" : country || "?", value });
    }
    if (columns.sector !== undefined) {
      sectorLines.push({ label: cashLine ? "cash" : sector || "?", value });
    }
    if (columns.date !== undefined) {
      const date =
        findDate(cells[columns.date] ?? "") ?? excelSerialDate(cells[columns.date] ?? "");
      if (date && (!latestDate || date > latestDate)) latestDate = date;
    }
  }
  if (lines === 0) return null;
  const scale = weightScale(weights);
  return {
    shape: "holdings",
    countries: toBreakdown(countryLines, resolveCountryCode, scale, "countries"),
    sectors: toBreakdown(sectorLines, resolveSectorId, scale, "sectors"),
    asOf: preambleDate(rows, header.row) ?? latestDate,
    lines,
  };
}

const NUMBER_TOKEN = /^[-+]?\d[\d.,]*%?$/;
const FILLER_TOKEN = /^(%|-|–|—|n\/a|na)$/i;

/**
 * Name and weight of a breakdown line. The weight is the first number after the name: a table
 * with a fund and an index column ("États-Unis 70,0 % 68,5 %") gives the fund's.
 */
export function splitBreakdownLine(
  line: string,
): { label: string; raw: string; percent: boolean } | null {
  const tokens = line
    .replace(/[;|\t]+/g, " ")
    .split(/\s+/)
    .filter(Boolean);
  for (let index = 1; index < tokens.length; index += 1) {
    if (!NUMBER_TOKEN.test(tokens[index])) continue;
    const rest = tokens.slice(index + 1);
    if (!rest.every((token) => NUMBER_TOKEN.test(token) || FILLER_TOKEN.test(token))) continue;
    const label = tokens
      .slice(0, index)
      .join(" ")
      .replace(/[\s:,-]+$/, "")
      .trim();
    if (!label || !/[a-zA-ZÀ-ɏ]/.test(label)) return null;
    return {
      label,
      raw: tokens[index],
      percent: tokens[index].endsWith("%") || rest[0] === "%",
    };
  }
  return null;
}

/** Table headings of a product page: group 1 for countries, group 2 for sectors. */
const SECTION_HEADING =
  /\b(?:(pays|countr\w*|geograph\w*|land|lander|pais(?:es)?|paes[ei]|regions?)|(secteur\w*|sector\w*|sektor\w*|settor\w*|industr\w*|branche\w*))\b/;

/**
 * A breakdown as text: one "name  percentage" per line (tabs, spaces or a separator between),
 * the way a product page's tables copy. Each name is sorted into countries or sectors.
 */
function parseBreakdownLines(rawLines: string[]): CompositionParseResult {
  const countryLines: RawLine[] = [];
  const sectorLines: RawLine[] = [];
  const unknown: RawLine[] = [];
  // Unrecognised lines ("Others") belong to the table they are listed in: the section a heading
  // or the previous recognised line set, else the next recognised line's. After a title that
  // is neither ("Top 10 holdings"), they belong to no table and are left out.
  let section = null as CompositionDimension | null;
  let detached = false;
  let pending: RawLine[] = [];
  // Sum of the current table, to spot an unlabelled total line.
  let tableSum = 0;
  let tableRows = 0;
  const place = (dimension: CompositionDimension, rows: RawLine[]) =>
    (dimension === "countries" ? countryLines : sectorLines).push(...rows);
  const enter = (dimension: CompositionDimension) => {
    if (section !== dimension && section !== null) {
      tableSum = 0;
      tableRows = 0;
    }
    section = dimension;
    detached = false;
    place(dimension, pending);
    pending = [];
  };
  const startTable = (dimension: CompositionDimension | null) => {
    tableSum = 0;
    tableRows = 0;
    if (dimension) {
      enter(dimension);
    } else {
      section = null;
      detached = true;
    }
  };
  let asOf: string | null = null;
  let lines = 0;
  let sawPercent = false;
  for (const rawLine of rawLines) {
    const line = rawLine.replace(/\t+/g, " ").trim();
    if (!line) continue;
    const heading = SECTION_HEADING.exec(normalizeName(line));
    const headingDimension = heading ? (heading[1] ? "countries" : "sectors") : null;
    // A heading that carries the composition date ("… au 30/11/2026") is not a weight.
    const date = findDate(line);
    if (date) {
      asOf ??= date;
      if (headingDimension) startTable(headingDimension);
      continue;
    }
    const split = splitBreakdownLine(line);
    const value = split ? parseWeight(split.raw) : null;
    if (!split || value === null) {
      // A title: a known table's heading, or another one that closes the current table.
      if (/[a-zA-ZÀ-ɏ]/.test(line)) startTable(headingDimension);
      continue;
    }
    const { label } = split;
    // Two letters are a country code only where countries are listed or as a last resort:
    // "IT 23,5 %" in a sector table is information technology, not Italy.
    const twoLetters = /^[A-Za-z]{2}$/.test(label);
    const sectorId = resolveSectorId(label);
    const countryCode =
      twoLetters && section !== "countries" && sectorId ? null : resolveCountryCode(label);
    if (isTotalLabel(label)) continue;
    if (!countryCode && !sectorId && isRunningTotal(value, tableSum, tableRows)) continue;
    if (split.percent) sawPercent = true;
    lines += 1;
    tableSum += Math.max(value, 0);
    tableRows += 1;
    if (isCashOrDerivative(label)) {
      // Counts against both tables: a factsheet lists cash once.
      countryLines.push({ label, value });
      sectorLines.push({ label, value });
    } else if (countryCode) {
      if (section !== "countries") enter("countries");
      countryLines.push({ label, value });
    } else if (sectorId) {
      if (section !== "sectors") enter("sectors");
      sectorLines.push({ label, value });
    } else if (section) {
      place(section, [{ label, value }]);
    } else if (detached) {
      lines -= 1;
    } else {
      pending.push({ label, value });
    }
  }
  unknown.push(...pending);
  const sum = [...countryLines, ...sectorLines, ...unknown].reduce(
    (total, line) => total + Math.max(line.value, 0),
    0,
  );
  // Fractions add up to about one per table (a page may hold both the countries and sectors).
  const tables = Math.max((countryLines.length > 0 ? 1 : 0) + (sectorLines.length > 0 ? 1 : 0), 1);
  const scale = !sawPercent && sum > 0 && sum <= 1.5 * tables ? 100 : 1;
  // Unrecognised lines belong to whichever table they were listed with; without that, they
  // go to the table that has lines, or are reported on their own.
  const unknownTarget: CompositionDimension | null =
    countryLines.length > 0 && sectorLines.length === 0
      ? "countries"
      : sectorLines.length > 0 && countryLines.length === 0
        ? "sectors"
        : null;
  const countries = toBreakdown(
    unknownTarget === "countries" ? [...countryLines, ...unknown] : countryLines,
    resolveCountryCode,
    scale,
    "countries",
  );
  const sectors = toBreakdown(
    unknownTarget === "sectors" ? [...sectorLines, ...unknown] : sectorLines,
    resolveSectorId,
    scale,
    "sectors",
  );
  if (unknownTarget === null) {
    for (const line of unknown) {
      countries.unmatched.push({
        label: line.label,
        percent: line.value * scale,
        dimension: "unknown",
      });
    }
  }
  return { shape: "breakdown", countries, sectors, asOf, lines };
}

function hasWeights(result: CompositionParseResult): boolean {
  return (
    result.countries.weights.length > 0 ||
    result.sectors.weights.length > 0 ||
    result.countries.unmatched.length > 0 ||
    result.sectors.unmatched.length > 0
  );
}

/** Parses a grid (one sheet): a holdings table if it has one, else a two-column breakdown. */
export function parseGrid(rows: Grid): CompositionParseResult | null {
  const header = findHeader(rows);
  if (header) {
    const holdings = parseHoldings(rows, header);
    if (holdings && hasWeights(holdings)) return holdings;
  }
  const breakdown = parseBreakdownLines(
    rows.map((cells) => cells.filter((cell) => cell.trim()).join("\t")),
  );
  return hasWeights(breakdown) ? breakdown : null;
}

/** Parses text pasted from a product page or a factsheet. */
export function parseCompositionText(text: string): CompositionParseResult {
  if (!text.trim()) throw new CompositionParseError("empty");
  const tabular = text.split(/\r?\n/).filter((line) => line.includes("\t") || line.includes(";"));
  if (tabular.length > 3) {
    const rows = text
      .split(/\r?\n/)
      .map((line) => line.split(line.includes("\t") ? "\t" : ";").map((cell) => cell.trim()));
    const header = findHeader(rows);
    if (header) {
      const holdings = parseHoldings(rows, header);
      if (holdings && hasWeights(holdings)) return holdings;
    }
  }
  const result = parseBreakdownLines(text.split(/\r?\n/));
  if (!hasWeights(result)) throw new CompositionParseError("no-table");
  return result;
}

/** Parses an issuer's composition file (CSV or .xlsx); the sheet with the most lines wins. */
export async function parseCompositionFile(bytes: Uint8Array): Promise<CompositionParseResult> {
  if (bytes.length === 0) throw new CompositionParseError("empty");
  let sheets: Grid[];
  try {
    const { workbook } = await readSpreadsheet(bytes);
    sheets = workbook.sheets.map((sheet) => sheet.rows);
  } catch (error) {
    if (error instanceof SpreadsheetError && error.message === "legacy-excel") {
      throw new CompositionParseError("legacy-excel");
    }
    throw new CompositionParseError("unreadable", String(error));
  }
  let best: CompositionParseResult | null = null;
  for (const rows of sheets) {
    const result = parseGrid(rows);
    if (!result) continue;
    const rank = (parsed: CompositionParseResult) => (parsed.shape === "holdings" ? 1 : 0);
    if (
      !best ||
      rank(result) > rank(best) ||
      (rank(result) === rank(best) && result.lines > best.lines)
    ) {
      best = result;
    }
  }
  if (!best) throw new CompositionParseError("no-table");
  return best;
}

/**
 * Basis points of a breakdown, ready for the classification: largest remainders so the total
 * never exceeds 100 % (the classification rejects more), weights below one basis point dropped.
 */
export function toBasisPoints(weights: CompositionWeight[]): { key: string; weight: number }[] {
  const total = weights.reduce((sum, weight) => sum + weight.percent, 0);
  const target = Math.min(10_000, Math.round(total * 100));
  const scaled = weights.map((weight) => {
    const exact = total > 0 ? (weight.percent / total) * target : 0;
    return { key: weight.key, floor: Math.floor(exact), rest: exact - Math.floor(exact) };
  });
  let remainder = target - scaled.reduce((sum, item) => sum + item.floor, 0);
  for (const item of [...scaled].sort((a, b) => b.rest - a.rest)) {
    if (remainder <= 0) break;
    item.floor += 1;
    remainder -= 1;
  }
  return scaled
    .filter((item) => item.floor > 0)
    .map((item) => ({ key: item.key, weight: item.floor }));
}
