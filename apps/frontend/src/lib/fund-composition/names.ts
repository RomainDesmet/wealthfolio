/**
 * Recognises the country and sector names issuers print in their composition files, in any of
 * the app's languages: country names come from the platform's own list of region names (so
 * "États-Unis", "Vereinigte Staaten" and "United States" all give US), sectors from the GICS
 * sector names and the usual ICB and French spellings.
 */

/** Lower-case, accents and punctuation folded, spaces collapsed. */
export function normalizeName(value: string): string {
  return value
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/&/g, " and ")
    .replace(/[^a-z0-9]+/g, " ")
    .trim();
}

const NAME_LOCALES = ["en", "fr", "de", "es", "it", "pt", "nl"];

const COUNTRY_ALIASES: Record<string, string> = {
  usa: "US",
  "u s": "US",
  "u s a": "US",
  "united states of america": "US",
  "etats unis d amerique": "US",
  america: "US",
  uk: "GB",
  "great britain": "GB",
  britain: "GB",
  england: "GB",
  "grande bretagne": "GB",
  "south korea": "KR",
  korea: "KR",
  "korea south": "KR",
  "korea republic of": "KR",
  "republic of korea": "KR",
  coree: "KR",
  "coree du sud": "KR",
  "taiwan province of china": "TW",
  "chinese taipei": "TW",
  "hong kong": "HK",
  hongkong: "HK",
  "hong kong sar": "HK",
  "hong kong sar china": "HK",
  "hong kong china": "HK",
  macau: "MO",
  macao: "MO",
  "macao sar": "MO",
  "macau sar": "MO",
  "macao sar china": "MO",
  "russian federation": "RU",
  "czech republic": "CZ",
  "republique tcheque": "CZ",
  turkey: "TR",
  turkiye: "TR",
  "the netherlands": "NL",
  holland: "NL",
  "pays bas": "NL",
  "viet nam": "VN",
  uae: "AE",
  "emirats arabes unis": "AE",
  "ivory coast": "CI",
  "cote d ivoire": "CI",
};

/**
 * Codes the platform names that are not countries of the ISO list: unions, deprecated codes
 * (East Germany, the USSR…), reserved and pseudo regions. "UK" reads as GB.
 */
const NOT_COUNTRIES = new Set(
  "AC AN BU CP CQ CS DD DG EA EU EZ FX IC QO SU TA TP UK UN XA XB YU ZR ZZ".split(" "),
);

let countryIndex: Map<string, string> | null = null;

function buildCountryIndex(): Map<string, string> {
  const index = new Map<string, string>();
  const codes: string[] = [];
  for (let first = 65; first <= 90; first += 1) {
    for (let second = 65; second <= 90; second += 1) {
      codes.push(String.fromCharCode(first, second));
    }
  }
  // Long names ("Hong Kong SAR China") and the short ones issuers print ("Hong Kong").
  const lists: Intl.DisplayNames[] = [];
  for (const locale of NAME_LOCALES) {
    for (const style of ["long", "short"] as const) {
      try {
        lists.push(new Intl.DisplayNames([locale], { type: "region", style, fallback: "none" }));
      } catch {
        // A platform without this locale or style: the others still name the regions.
      }
    }
  }
  for (const names of lists) {
    for (const code of codes) {
      if (NOT_COUNTRIES.has(code)) continue;
      let name: string | undefined;
      try {
        name = names.of(code);
      } catch {
        name = undefined;
      }
      if (!name) continue;
      const key = normalizeName(name);
      if (key && !index.has(key)) index.set(key, code);
    }
  }
  for (const [alias, code] of Object.entries(COUNTRY_ALIASES)) index.set(alias, code);
  return index;
}

/** ISO 3166-1 alpha-2 code of a country name or code, or `null`. */
export function resolveCountryCode(raw: string): string | null {
  const value = raw.trim();
  if (!value) return null;
  if (/^[A-Za-z]{2}$/.test(value)) {
    const code = value.toUpperCase();
    if (code === "UK") return "GB";
    if (NOT_COUNTRIES.has(code)) return null;
    // Two letters are a code only if the platform knows the region.
    try {
      const known = new Intl.DisplayNames(["en"], { type: "region", fallback: "none" }).of(code);
      return known ? code : null;
    } catch {
      return null;
    }
  }
  countryIndex ??= buildCountryIndex();
  return countryIndex.get(normalizeName(value)) ?? null;
}

/** GICS sector ids of the `industries_gics` taxonomy, by the names issuers use. */
const SECTOR_NAMES: Record<string, string[]> = {
  "10": ["energy", "energie", "oil and gas", "petrole et gaz", "energia"],
  "15": [
    "materials",
    "basic materials",
    "materiaux",
    "materiaux de base",
    "matieres premieres",
    "chemicals",
    "materiales",
    "materialien",
  ],
  "20": [
    "industrials",
    "industrial",
    "industrie",
    "industries",
    "biens d equipement",
    "industria",
    "industriales",
  ],
  "25": [
    "consumer discretionary",
    "consumer cyclical",
    "consumer cyclicals",
    "consommation discretionnaire",
    "biens de consommation cyclique",
    "biens de consommation discretionnaire",
    "consommation cyclique",
    "consumo discrecional",
    "nicht basiskonsumguter",
  ],
  "30": [
    "consumer staples",
    "consumer defensive",
    "consumer non cyclical",
    "biens de consommation de base",
    "consommation de base",
    "consommation non cyclique",
    "produits de consommation de base",
    "consumo basico",
    "basiskonsumguter",
  ],
  "35": ["health care", "healthcare", "sante", "soins de sante", "salud", "gesundheitswesen"],
  "40": [
    "financials",
    "financial",
    "financial services",
    "finance",
    "finances",
    "services financiers",
    "societes financieres",
    "banks",
    "banking",
    "banques",
    "banque",
    "insurance",
    "assurance",
    "assurances",
    "finanzwesen",
    "financiero",
  ],
  "45": [
    "information technology",
    "it",
    "technology",
    "tech",
    "technologies de l information",
    "technologie de l information",
    "technologie",
    "technologies",
    "informatique",
    "tecnologia de la informacion",
    "informationstechnologie",
  ],
  "50": [
    "communication services",
    "communication",
    "communications",
    "telecommunications",
    "telecommunication services",
    "telecoms",
    "services de communication",
    "services de telecommunication",
    "media",
    "servicios de comunicacion",
    "kommunikationsdienste",
  ],
  "55": [
    "utilities",
    "services aux collectivites",
    "services publics",
    "services collectifs",
    "versorgungsbetriebe",
    "servicios publicos",
  ],
  "60": ["real estate", "realestate", "immobilier", "inmobiliario", "immobilien", "reits"],
};

const sectorIndex = new Map<string, string>(
  Object.entries(SECTOR_NAMES).flatMap(([id, names]) =>
    names.map((name) => [normalizeName(name), id] as [string, string]),
  ),
);

/** GICS sector id ("10"–"60") of a sector name, or `null`. */
export function resolveSectorId(raw: string): string | null {
  const key = normalizeName(raw);
  if (!key) return null;
  return sectorIndex.get(key) ?? (/^(10|15|20|25|30|35|40|45|50|55|60)$/.test(key) ? key : null);
}

/**
 * Lines that are not an exposure: cash, money market, currency forwards, futures and other
 * derivatives. They are left out and the rest is spread over the remaining weight.
 */
export function isCashOrDerivative(raw: string): boolean {
  const key = normalizeName(raw);
  if (!key) return false;
  return /\b(cash|liquidites?|tresorerie|money market|monetaire|derivatives?|derives?|futures?|forwards?|swaps?|fx|currency|devises?|collateral|margin|marge)\b/.test(
    key,
  );
}
