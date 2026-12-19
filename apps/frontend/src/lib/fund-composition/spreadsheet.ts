/**
 * Reads the first rows of an issuer's composition file into a grid of text cells: CSV (comma,
 * semicolon or tab, any of the usual encodings) or Excel 2007+ (.xlsx). The workbook is a zip of
 * XML parts; it is read here with the browser's own inflater rather than a spreadsheet library.
 */

export type Grid = string[][];

/** A spreadsheet's sheets, in workbook order. */
export interface Workbook {
  sheets: { name: string; rows: Grid }[];
}

const ZIP_LOCAL_HEADER = 0x04034b50;
const ZIP_CENTRAL_HEADER = 0x02014b50;
const ZIP_END_OF_DIRECTORY = 0x06054b50;

export class SpreadsheetError extends Error {}

function isZip(bytes: Uint8Array): boolean {
  return bytes.length > 4 && bytes[0] === 0x50 && bytes[1] === 0x4b;
}

/** Old binary Excel (.xls) files start with the OLE2 signature. */
function isLegacyExcel(bytes: Uint8Array): boolean {
  return (
    bytes.length > 8 &&
    bytes[0] === 0xd0 &&
    bytes[1] === 0xcf &&
    bytes[2] === 0x11 &&
    bytes[3] === 0xe0
  );
}

async function inflateRaw(data: Uint8Array): Promise<Uint8Array> {
  const body = new Response(data as BodyInit).body;
  if (!body) return new Uint8Array();
  const stream = body.pipeThrough(new DecompressionStream("deflate-raw"));
  return new Uint8Array(await new Response(stream).arrayBuffer());
}

/** Entries of a zip archive, by name; only stored and deflated entries are supported. */
export async function readZip(bytes: Uint8Array): Promise<Map<string, Uint8Array>> {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let end = -1;
  for (let i = bytes.length - 22; i >= Math.max(0, bytes.length - 65_557); i -= 1) {
    if (view.getUint32(i, true) === ZIP_END_OF_DIRECTORY) {
      end = i;
      break;
    }
  }
  if (end < 0) throw new SpreadsheetError("not a zip archive");
  const count = view.getUint16(end + 10, true);
  let offset = view.getUint32(end + 16, true);
  const decoder = new TextDecoder();
  const entries = new Map<string, Uint8Array>();
  for (let index = 0; index < count; index += 1) {
    if (view.getUint32(offset, true) !== ZIP_CENTRAL_HEADER) {
      throw new SpreadsheetError("corrupt zip directory");
    }
    const method = view.getUint16(offset + 10, true);
    const compressedSize = view.getUint32(offset + 20, true);
    const nameLength = view.getUint16(offset + 28, true);
    const extraLength = view.getUint16(offset + 30, true);
    const commentLength = view.getUint16(offset + 32, true);
    const localOffset = view.getUint32(offset + 42, true);
    const name = decoder.decode(bytes.subarray(offset + 46, offset + 46 + nameLength));
    offset += 46 + nameLength + extraLength + commentLength;

    if (view.getUint32(localOffset, true) !== ZIP_LOCAL_HEADER) {
      throw new SpreadsheetError("corrupt zip entry");
    }
    const dataStart =
      localOffset +
      30 +
      view.getUint16(localOffset + 26, true) +
      view.getUint16(localOffset + 28, true);
    const data = bytes.subarray(dataStart, dataStart + compressedSize);
    if (method === 0) entries.set(name, data);
    else if (method === 8) entries.set(name, await inflateRaw(data));
  }
  return entries;
}

function parseXml(bytes: Uint8Array | undefined): Document | null {
  if (!bytes) return null;
  return new DOMParser().parseFromString(new TextDecoder().decode(bytes), "application/xml");
}

/** Elements by local name, whatever namespace prefix the producer used. */
function byLocalName(parent: Document | Element, name: string): Element[] {
  return Array.from(parent.getElementsByTagNameNS("*", name));
}

function columnIndex(reference: string): number {
  let index = 0;
  for (const char of reference) {
    const code = char.charCodeAt(0);
    if (code < 65 || code > 90) break;
    index = index * 26 + (code - 64);
  }
  return index - 1;
}

function cellText(cell: Element, sharedStrings: string[]): string {
  const type = cell.getAttribute("t");
  if (type === "inlineStr") {
    return byLocalName(cell, "t")
      .map((node) => node.textContent ?? "")
      .join("");
  }
  const value = byLocalName(cell, "v")[0]?.textContent ?? "";
  if (type === "s") return sharedStrings[Number(value)] ?? "";
  return value;
}

/** Reads every sheet of an .xlsx workbook as text cells (numbers keep their stored form). */
export async function readXlsx(bytes: Uint8Array): Promise<Workbook> {
  const entries = await readZip(bytes);
  const sharedStrings = byLocalName(
    parseXml(entries.get("xl/sharedStrings.xml")) ?? new Document(),
    "si",
  ).map((item) =>
    byLocalName(item, "t")
      .map((node) => node.textContent ?? "")
      .join(""),
  );

  const workbook = parseXml(entries.get("xl/workbook.xml"));
  const relations = parseXml(entries.get("xl/_rels/workbook.xml.rels"));
  if (!workbook) throw new SpreadsheetError("not an Excel workbook");
  const targetById = new Map(
    (relations ? byLocalName(relations, "Relationship") : []).map((relation) => [
      relation.getAttribute("Id") ?? "",
      relation.getAttribute("Target") ?? "",
    ]),
  );

  const sheets: Workbook["sheets"] = [];
  byLocalName(workbook, "sheet").forEach((sheet, index) => {
    const relationId =
      sheet.getAttribute("r:id") ??
      sheet.getAttributeNS(
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
        "id",
      ) ??
      "";
    const target = targetById.get(relationId) ?? `worksheets/sheet${index + 1}.xml`;
    const path = target.startsWith("/") ? target.slice(1) : `xl/${target.replace(/^\.\//, "")}`;
    sheets.push({ name: sheet.getAttribute("name") ?? `Sheet${index + 1}`, rows: [] });
    const document = parseXml(entries.get(path));
    if (!document) return;
    const rows: Grid = [];
    for (const row of byLocalName(document, "row")) {
      const rowNumber = Number(row.getAttribute("r")) || rows.length + 1;
      const cells: string[] = [];
      let next = 0;
      for (const cell of byLocalName(row, "c")) {
        const reference = cell.getAttribute("r");
        const column = reference ? columnIndex(reference) : next;
        cells[column] = cellText(cell, sharedStrings);
        next = column + 1;
      }
      while (rows.length < rowNumber - 1) rows.push([]);
      rows.push(Array.from(cells, (cell) => cell ?? ""));
    }
    sheets[sheets.length - 1].rows = rows;
  });
  return { sheets };
}

/** Text of a file in whichever of UTF-8 (with or without BOM), UTF-16 or Windows-1252 it is. */
export function decodeText(bytes: Uint8Array): string {
  if (bytes[0] === 0xff && bytes[1] === 0xfe) return new TextDecoder("utf-16le").decode(bytes);
  if (bytes[0] === 0xfe && bytes[1] === 0xff) return new TextDecoder("utf-16be").decode(bytes);
  try {
    return new TextDecoder("utf-8", { fatal: true }).decode(bytes).replace(/^﻿/, "");
  } catch {
    return new TextDecoder("windows-1252").decode(bytes);
  }
}

/**
 * The delimiter that splits the most lines into the same number of fields (two or more): the
 * table's rows agree, a preamble or a header written with another separator does not. A comma
 * between two digits is a decimal comma, not a separator ("États-Unis;62,5").
 */
function detectDelimiter(lines: string[]): string {
  const candidates = [";", "\t", "|", ","];
  let best = ",";
  let bestScore = 0;
  let bestWidth = 0;
  for (const delimiter of candidates) {
    const counts = new Map<number, number>();
    for (const line of lines) {
      const text = delimiter === "," ? line.replace(/(\d),(\d)/g, "$1.$2") : line;
      const fields = splitCsvLine(text, delimiter).length;
      if (fields > 1) counts.set(fields, (counts.get(fields) ?? 0) + 1);
    }
    for (const [width, score] of counts) {
      if (score > bestScore || (score === bestScore && width > bestWidth)) {
        best = delimiter;
        bestScore = score;
        bestWidth = width;
      }
    }
  }
  return best;
}

function splitCsvLine(line: string, delimiter: string): string[] {
  const cells: string[] = [];
  let cell = "";
  let quoted = false;
  for (let i = 0; i < line.length; i += 1) {
    const char = line[i];
    if (quoted) {
      if (char === '"' && line[i + 1] === '"') {
        cell += '"';
        i += 1;
      } else if (char === '"') {
        quoted = false;
      } else {
        cell += char;
      }
    } else if (char === '"') {
      quoted = true;
    } else if (char === delimiter) {
      cells.push(cell);
      cell = "";
    } else {
      cell += char;
    }
  }
  cells.push(cell);
  return cells.map((value) => value.trim());
}

/** Splits CSV text into rows; the delimiter is the one giving the widest table. */
export function readCsv(text: string): Grid {
  const lines = text.split(/\r\n|\n|\r/);
  const delimiter = detectDelimiter(lines.slice(0, 60).filter((line) => line.trim()));
  return lines.map((line) => (line.trim() ? splitCsvLine(line, delimiter) : []));
}

export type SpreadsheetKind = "xlsx" | "csv";

/** Reads a composition file into sheets of text cells. */
export async function readSpreadsheet(
  bytes: Uint8Array,
): Promise<{ kind: SpreadsheetKind; workbook: Workbook }> {
  if (isLegacyExcel(bytes)) {
    throw new SpreadsheetError("legacy-excel");
  }
  if (isZip(bytes)) {
    return { kind: "xlsx", workbook: await readXlsx(bytes) };
  }
  return { kind: "csv", workbook: { sheets: [{ name: "", rows: readCsv(decodeText(bytes)) }] } };
}
