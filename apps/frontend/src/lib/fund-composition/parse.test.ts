// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import {
  CompositionParseError,
  findDate,
  parseCompositionFile,
  parseCompositionText,
  parseWeight,
  toBasisPoints,
  type CompositionBreakdown,
} from "./parse";
import { resolveCountryCode, resolveSectorId } from "./names";
import { buildXlsx } from "./test-xlsx";

// Synthetic samples written for these tests: they copy the column layout of each issuer's
// export, never its content (names and weights are made up).

const encode = (text: string) => new TextEncoder().encode(text);

function weightOf(breakdown: CompositionBreakdown, key: string): number {
  return breakdown.weights.find((weight) => weight.key === key)?.percent ?? 0;
}

describe("names", () => {
  it("recognises countries in several languages, codes and aliases", () => {
    expect(resolveCountryCode("United States")).toBe("US");
    expect(resolveCountryCode("États-Unis")).toBe("US");
    expect(resolveCountryCode("Etats Unis")).toBe("US");
    expect(resolveCountryCode("Vereinigte Staaten")).toBe("US");
    expect(resolveCountryCode("Royaume-Uni")).toBe("GB");
    expect(resolveCountryCode("Corée du Sud")).toBe("KR");
    expect(resolveCountryCode("Pays-Bas")).toBe("NL");
    expect(resolveCountryCode("JP")).toBe("JP");
    expect(resolveCountryCode("USA")).toBe("US");
    expect(resolveCountryCode("Autres")).toBeNull();
    expect(resolveCountryCode("European Union")).toBeNull();
  });

  it("maps GICS, ICB and French sector names to GICS sectors", () => {
    expect(resolveSectorId("Information Technology")).toBe("45");
    expect(resolveSectorId("Technologies de l'information")).toBe("45");
    expect(resolveSectorId("Communication")).toBe("50");
    expect(resolveSectorId("Biens de consommation de base")).toBe("30");
    expect(resolveSectorId("Consommation discrétionnaire")).toBe("25");
    expect(resolveSectorId("Banks")).toBe("40");
    expect(resolveSectorId("Santé")).toBe("35");
    expect(resolveSectorId("Services aux collectivités")).toBe("55");
    expect(resolveSectorId("Something else")).toBeNull();
  });
});

describe("numbers and dates", () => {
  it("reads weights with either decimal separator", () => {
    expect(parseWeight("5.66")).toBe(5.66);
    expect(parseWeight("5,66 %")).toBe(5.66);
    expect(parseWeight("0,0566")).toBe(0.0566);
    expect(parseWeight("1,234.5")).toBe(1234.5);
    expect(parseWeight("1.234,5")).toBe(1234.5);
    expect(parseWeight("n/a")).toBeNull();
    expect(parseWeight("")).toBeNull();
  });

  it("finds composition dates in the usual spellings", () => {
    expect(findDate('Fund Holdings as of "17/Dec/2026"')).toBe("2026-12-17");
    expect(findDate("Date : 16/12/2026")).toBe("2026-12-16");
    expect(findDate("Stand 16.12.2026")).toBe("2026-12-16");
    expect(findDate("au 30 nov. 2026")).toBe("2026-11-30");
    expect(findDate("As of Nov 30, 2026")).toBe("2026-11-30");
    expect(findDate("2026-11-30")).toBe("2026-11-30");
    expect(findDate("31/02/2026")).toBeNull();
  });
});

describe("holdings files", () => {
  it("reads an iShares-style CSV: preamble date, Location and Sector columns, cash left out", async () => {
    const csv = [
      'Fund Holdings as of,"17/Dec/2026"',
      "",
      "Ticker,Name,Sector,Asset Class,Market Value,Weight (%),Notional Value,Shares,Price,Location,Exchange,Market Currency",
      '"AAA","ALPHA CORP","Information Technology","Equity","1,000.00","40.00","1,000.00","10.00","100.00","United States","NYSE","USD"',
      '"BBB","BETA PLC","Financials","Equity","500.00","20.00","500.00","10.00","50.00","United Kingdom","London Stock Exchange","GBP"',
      '"CCC","GAMMA KK","Industrials","Equity","500.00","19.00","500.00","10.00","50.00","Japan","Tokyo Stock Exchange","JPY"',
      '"DDD","DELTA AG","Information Technology","Equity","500.00","20.00","500.00","10.00","50.00","Germany","Xetra","EUR"',
      '"EUR","EUR CASH","Cash and/or Derivatives","Cash","25.00","1.00","25.00","25.00","1.00","European Union","-","EUR"',
      "",
      '"The content is for information only."',
    ].join("\n");

    const result = await parseCompositionFile(encode(csv));

    expect(result.shape).toBe("holdings");
    expect(result.asOf).toBe("2026-12-17");
    expect(result.lines).toBe(5);
    // The cash line (1 %) is left out and the rest spread over the remaining 99 %.
    expect(result.countries.excludedPercent).toBeCloseTo(1, 5);
    expect(weightOf(result.countries, "US")).toBeCloseTo((40 / 99) * 100, 5);
    expect(weightOf(result.countries, "GB")).toBeCloseTo((20 / 99) * 100, 5);
    expect(weightOf(result.sectors, "45")).toBeCloseTo((60 / 99) * 100, 5);
    expect(weightOf(result.sectors, "20")).toBeCloseTo((19 / 99) * 100, 5);
    expect(result.countries.unmatched).toEqual([]);
    expect(result.countries.weights.reduce((sum, weight) => sum + weight.percent, 0)).toBeCloseTo(
      100,
      5,
    );
  });

  it("reads a French holdings workbook with fraction weights, a date column and a semicolon-free layout", async () => {
    const bytes = await buildXlsx([
      {
        name: "Composition",
        rows: [
          ["Composition du fonds"],
          ["Fonds", "ETF exemple"],
          [],
          ["Date", "Code ISIN", "Libellé", "Classe d'actifs", "Devise", "Poids", "Secteur", "Pays"],
          ["2026-12-16", "XX0000000001", "Société A", "Action", "EUR", 0.5, "Finance", "France"],
          ["2026-12-16", "XX0000000002", "Société B", "Action", "EUR", 0.3, "Banques", "Espagne"],
          [
            "2026-12-16",
            "XX0000000003",
            "Société C",
            "Action",
            "EUR",
            0.15,
            "Assurance",
            "Allemagne",
          ],
          ["2026-12-16", "XX0000000004", "Société D", "Action", "EUR", 0.05, "Finance", "Atlantis"],
        ],
      },
    ]);

    const result = await parseCompositionFile(bytes);

    expect(result.shape).toBe("holdings");
    expect(result.asOf).toBe("2026-12-16");
    expect(weightOf(result.countries, "FR")).toBeCloseTo(50, 5);
    expect(weightOf(result.countries, "ES")).toBeCloseTo(30, 5);
    expect(weightOf(result.countries, "DE")).toBeCloseTo(15, 5);
    // An unknown country keeps its weight out of the covered share.
    expect(result.countries.unmatched).toEqual([
      { label: "Atlantis", percent: expect.closeTo(5, 5), dimension: "countries" },
    ]);
    expect(weightOf(result.sectors, "40")).toBeCloseTo(100, 5);
  });

  it("reads an Xtrackers-style workbook: Country, Industry Classification and Weighting, stored uncompressed", async () => {
    const bytes = await buildXlsx(
      [
        { name: "Notes", rows: [["Disclaimer"]] },
        {
          name: "Constituents",
          rows: [
            ["Constituent list as of 15.12.2026"],
            [
              "Name",
              "ISIN",
              "Country",
              "Currency",
              "Exchange",
              "Type of Security",
              "Rating",
              "Primary Listing",
              "Industry Classification",
              "Weighting",
            ],
            [
              "ONE INC",
              "XX01",
              "United States",
              "USD",
              "-",
              "Equity",
              "-",
              "-",
              "Health Care",
              "60.00%",
            ],
            [
              "TWO SA",
              "XX02",
              "Switzerland",
              "CHF",
              "-",
              "Equity",
              "-",
              "-",
              "Health Care",
              "30.00%",
            ],
            [
              "THREE NV",
              "XX03",
              "Netherlands",
              "EUR",
              "-",
              "Equity",
              "-",
              "-",
              "Materials",
              "10.00%",
            ],
          ],
        },
      ],
      { deflate: false },
    );

    const result = await parseCompositionFile(bytes);

    expect(result.shape).toBe("holdings");
    expect(result.asOf).toBe("2026-12-15");
    expect(weightOf(result.countries, "US")).toBeCloseTo(60, 5);
    expect(weightOf(result.countries, "CH")).toBeCloseTo(30, 5);
    expect(weightOf(result.sectors, "35")).toBeCloseTo(90, 5);
    expect(weightOf(result.sectors, "15")).toBeCloseTo(10, 5);
  });

  it("reads a semicolon CSV in Windows-1252 with decimal commas", async () => {
    const text = "Nom;Pays;Secteur;Poids (%)\nA;États-Unis;Santé;70,5\nB;Japon;Énergie;29,5\n";
    const bytes = new Uint8Array([...text].map((char) => char.charCodeAt(0)));

    const result = await parseCompositionFile(bytes);

    expect(weightOf(result.countries, "US")).toBeCloseTo(70.5, 5);
    expect(weightOf(result.countries, "JP")).toBeCloseTo(29.5, 5);
    expect(weightOf(result.sectors, "10")).toBeCloseTo(29.5, 5);
  });

  it("refuses an old binary Excel file with a clear code", async () => {
    const legacy = new Uint8Array([0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1, 0, 0]);
    await expect(parseCompositionFile(legacy)).rejects.toMatchObject({ code: "legacy-excel" });
  });

  it("says when a file holds no table", async () => {
    await expect(parseCompositionFile(encode("hello\nworld\n"))).rejects.toBeInstanceOf(
      CompositionParseError,
    );
  });
});

describe("pasted breakdowns", () => {
  it("sorts a product page's country and sector tables, leaving 'Others' uncovered", () => {
    const text = [
      "Répartition par pays au 30/11/2026",
      "États-Unis\t70,00 %",
      "Japon\t6,00 %",
      "Royaume-Uni\t4,00 %",
      "Autres\t20,00 %",
      "",
      "Répartition sectorielle",
      "Technologies de l'information\t30,00 %",
      "Finance\t20,00 %",
      "Santé\t50,00 %",
    ].join("\n");

    const result = parseCompositionText(text);

    expect(result.shape).toBe("breakdown");
    expect(result.asOf).toBe("2026-11-30");
    expect(weightOf(result.countries, "US")).toBeCloseTo(70, 5);
    expect(weightOf(result.countries, "JP")).toBeCloseTo(6, 5);
    expect(result.countries.weights.reduce((sum, weight) => sum + weight.percent, 0)).toBeCloseTo(
      80,
      5,
    );
    expect(result.countries.unmatched.map((line) => line.label)).toEqual(["Autres"]);
    expect(weightOf(result.sectors, "35")).toBeCloseTo(50, 5);
    expect(weightOf(result.sectors, "45")).toBeCloseTo(30, 5);
  });

  it("keeps each table's 'Others' line in its own table", () => {
    const result = parseCompositionText(
      [
        "Répartition par pays",
        "États-Unis 97,1 %",
        "Canada 1,2 %",
        "Autres 1,7 %",
        "Répartition sectorielle",
        "Technologies de l'information 60 %",
        "Santé 39,3 %",
        "Autres 0,7 %",
      ].join("\n"),
    );
    expect(result.countries.unmatched).toEqual([
      { label: "Autres", percent: expect.closeTo(1.7, 5), dimension: "countries" },
    ]);
    expect(result.sectors.unmatched).toEqual([
      { label: "Autres", percent: expect.closeTo(0.7, 5), dimension: "sectors" },
    ]);
  });

  it("reads fractions and a top-ten table without inflating it", () => {
    const result = parseCompositionText("United States 0.40\nJapan 0.10\n");
    expect(weightOf(result.countries, "US")).toBeCloseTo(40, 5);
    expect(weightOf(result.countries, "JP")).toBeCloseTo(10, 5);
  });

  it("rejects text without weights", () => {
    expect(() => parseCompositionText("just words")).toThrow(CompositionParseError);
    expect(() => parseCompositionText("   ")).toThrow(CompositionParseError);
  });
});

describe("basis points", () => {
  it("never exceeds 100 % and keeps the uncovered rest", () => {
    const three = [
      { key: "A", label: "A", percent: 100 / 3 },
      { key: "B", label: "B", percent: 100 / 3 },
      { key: "C", label: "C", percent: 100 / 3 },
    ];
    const points = toBasisPoints(three);
    expect(points.reduce((sum, item) => sum + item.weight, 0)).toBe(10_000);

    const partial = toBasisPoints([
      { key: "US", label: "US", percent: 70 },
      { key: "JP", label: "JP", percent: 6.005 },
    ]);
    expect(partial).toEqual([
      { key: "US", weight: 7000 },
      { key: "JP", weight: 601 },
    ]);
  });
});

describe("review fixes", () => {
  it("skips a total line instead of halving every weight", () => {
    const file = parseCompositionText(
      ["Pays;Poids (%)", "États-Unis;70", "Japon;30", "Total;100", ""].join("\n"),
    );
    expect(weightOf(file.countries, "US")).toBeCloseTo(70, 5);
    expect(weightOf(file.countries, "JP")).toBeCloseTo(30, 5);
    expect(file.countries.unmatched).toEqual([]);

    const pasted = parseCompositionText(
      ["Répartition par pays", "États-Unis 70,00 %", "Japon 30,00 %", "Total 100,00 %"].join("\n"),
    );
    expect(weightOf(pasted.countries, "US")).toBeCloseTo(70, 5);
    expect(pasted.countries.unmatched).toEqual([]);

    // An unlabelled total row ("Ensemble"), the whole table's sum, is not a weight either.
    const unlabelled = parseCompositionText(
      ["Pays", "États-Unis 70 %", "Japon 30 %", "Ensemble 100 %"].join("\n"),
    );
    expect(weightOf(unlabelled.countries, "US")).toBeCloseTo(70, 5);
    // A row equal to the rows above it inside the table stays: France is 10 %.
    const small = parseCompositionText(
      ["Pays", "Japon 5 %", "Canada 5 %", "France 10 %"].join("\n"),
    );
    expect(weightOf(small.countries, "FR")).toBeCloseTo(10, 5);
  });

  it("leaves a top-ten list pasted below the country table out of it", () => {
    const result = parseCompositionText(
      [
        "Répartition par pays",
        "États-Unis 70 %",
        "Japon 30 %",
        "",
        "Top 10 positions",
        "Alpha Corp 5 %",
        "Beta Inc 4 %",
      ].join("\n"),
    );
    expect(weightOf(result.countries, "US")).toBeCloseTo(70, 5);
    expect(result.countries.unmatched).toEqual([]);
  });

  it("reads percent-formatted spreadsheet cells under a '%' header", async () => {
    // Excel stores "70.00 %" as 0.7, whatever the header says.
    const bytes = await buildXlsx([
      {
        name: "Holdings",
        rows: [
          ["Name", "Country", "Sector", "Weight (%)"],
          ["Alpha", "United States", "Financials", 0.7],
          ["Beta", "Japan", "Energy", 0.3],
        ],
      },
    ]);
    const result = await parseCompositionFile(bytes);
    expect(weightOf(result.countries, "US")).toBeCloseTo(70, 5);
    expect(weightOf(result.sectors, "10")).toBeCloseTo(30, 5);
  });

  it("recognises Hong Kong and Macao as issuers print them", () => {
    expect(resolveCountryCode("Hong Kong")).toBe("HK");
    expect(resolveCountryCode("Hongkong")).toBe("HK");
    expect(resolveCountryCode("Macao")).toBe("MO");
    expect(resolveCountryCode("Macau")).toBe("MO");
  });

  it("picks the separator the table's rows agree on, not a comma header", async () => {
    const csv = [
      "Export, fonds exemple, part A, EUR, 28/11/2026",
      "Pays;Secteur;Poids",
      "États-Unis;Finance;62,5",
      "Japon;Énergie;37,5",
    ].join("\n");
    const result = await parseCompositionFile(encode(csv));
    expect(weightOf(result.countries, "US")).toBeCloseTo(62.5, 5);
    expect(weightOf(result.countries, "JP")).toBeCloseTo(37.5, 5);
  });

  it("takes the fund's column of a fund/index table", () => {
    const result = parseCompositionText(
      ["Pays Fonds Indice", "États-Unis 70,0 % 68,5 %", "Japon 30,0 % 31,5 %"].join("\n"),
    );
    expect(weightOf(result.countries, "US")).toBeCloseTo(70, 5);
    expect(weightOf(result.countries, "JP")).toBeCloseTo(30, 5);
    const bare = parseCompositionText(["États-Unis 70,0 68,5", "Japon 30,0 31,5"].join("\n"));
    expect(weightOf(bare.countries, "US")).toBeCloseTo(70, 5);
  });

  it("leaves out a cash line that names no country nor sector", () => {
    const result = parseCompositionText(
      [
        "Name;Country;Sector;Asset Class;Weight (%)",
        "Alpha;United States;Financials;Equity;90",
        "Euro cash;;;Cash;10",
        "Beta;;;;",
        "",
      ].join("\n"),
    );
    expect(result.countries.excludedPercent).toBeCloseTo(10, 5);
    expect(weightOf(result.countries, "US")).toBeCloseTo(100, 5);
  });

  it("reads 'IT' in a sector table as information technology, not Italy", () => {
    const result = parseCompositionText(
      ["Répartition sectorielle", "IT 23,5 %", "Santé 76,5 %"].join("\n"),
    );
    expect(weightOf(result.sectors, "45")).toBeCloseTo(23.5, 5);
    expect(result.countries.weights).toEqual([]);
    // Among countries, IT is Italy.
    const countries = parseCompositionText(["Pays", "IT 40 %", "FR 60 %"].join("\n"));
    expect(weightOf(countries.countries, "IT")).toBeCloseTo(40, 5);
  });
});
