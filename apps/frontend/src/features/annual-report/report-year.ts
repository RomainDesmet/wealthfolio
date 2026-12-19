// Quelle année le bilan couvre, et ses bornes. Les dates sont des jours du calendrier
// (YYYY-MM-DD) dans le fuseau de l'application : `todayISO` vient de
// `formatZonedDateKey(new Date(), settings.timezone)`.

export const ANNUAL_REPORT_PATH = "/report/annual";
export const ANNUAL_REPORT_YEAR_PARAM = "year";

/** Pas d'année avant 1970 : c'est la borne des sélecteurs d'année de l'application. */
const MIN_YEAR = 1970;
/** Sans première opération connue, le sélecteur remonte dix ans. */
const FALLBACK_SPAN = 10;

export interface ReportPeriod {
  year: number;
  /** L'année en cours : le bilan s'arrête à aujourd'hui. */
  isCurrent: boolean;
  /** YYYY-01-01 : le début des flux de l'année (dépenses, revenus). */
  startDate: string;
  /**
   * Le 31 décembre de l'année précédente : l'ouverture des valorisations (patrimoine,
   * performance), pour que la clôture d'une année soit l'ouverture de la suivante.
   */
  openingDate: string;
  /** YYYY-12-31, ou aujourd'hui pour l'année en cours. */
  endDate: string;
  /** YYYY-12-31, la fin du calendrier de l'année (axe des courbes). */
  yearEnd: string;
  /** Aujourd'hui : la date des sections qui n'ont pas d'historique. */
  asOf: string;
}

export function yearOf(dateISO: string): number {
  return Number(dateISO.slice(0, 4));
}

/** L'année d'une date `YYYY-MM-DD…`, ou `null` si la date n'en est pas une. */
function yearOfStart(startDateISO: string | null | undefined): number | null {
  return startDateISO && /^\d{4}-/.test(startDateISO) ? yearOf(startDateISO) : null;
}

/**
 * La dernière année complète, sans remonter avant la première opération : celui qui a
 * commencé cette année n'a pas encore d'année complète, il voit l'année en cours.
 */
export function defaultReportYear(todayISO: string, startDateISO?: string | null): number {
  const current = yearOf(todayISO);
  const start = yearOfStart(startDateISO);
  return start != null && start >= current ? current : current - 1;
}

/** `?year=2025` lu dans l'adresse ; `null` hors de 1970..année en cours. */
export function parseReportYear(value: string | null | undefined, todayISO: string): number | null {
  if (!value || !/^\d{4}$/.test(value)) return null;
  const year = Number(value);
  return year >= MIN_YEAR && year <= yearOf(todayISO) ? year : null;
}

/** L'année de l'adresse si elle est proposée, sinon l'année par défaut. */
export function resolveReportYear(
  value: string | null | undefined,
  todayISO: string,
  startDateISO?: string | null,
): number {
  const year = parseReportYear(value, todayISO);
  return year != null && selectableYears(todayISO, startDateISO).includes(year)
    ? year
    : defaultReportYear(todayISO, startDateISO);
}

export function reportPeriod(year: number, todayISO: string): ReportPeriod {
  const isCurrent = year === yearOf(todayISO);
  const yearEnd = `${year}-12-31`;
  return {
    year,
    isCurrent,
    startDate: `${year}-01-01`,
    openingDate: `${year - 1}-12-31`,
    endDate: isCurrent && todayISO < yearEnd ? todayISO : yearEnd,
    yearEnd,
    asOf: todayISO,
  };
}

/**
 * Les années proposées, de la plus récente à celle de la première opération (dix ans
 * sans première opération connue).
 */
export function selectableYears(todayISO: string, startDateISO?: string | null): number[] {
  const current = yearOf(todayISO);
  const start = yearOfStart(startDateISO);
  const first = Math.max(MIN_YEAR, Math.min(current, start ?? current - FALLBACK_SPAN));
  const years: number[] = [];
  for (let year = current; year >= first; year -= 1) years.push(year);
  return years;
}

export function annualReportHref(year?: number): string {
  return year == null
    ? ANNUAL_REPORT_PATH
    : `${ANNUAL_REPORT_PATH}?${ANNUAL_REPORT_YEAR_PARAM}=${year}`;
}

/** Les douze mois de l'année, `YYYY-MM`. */
export function monthsOfYear(year: number): string[] {
  return Array.from({ length: 12 }, (_, index) => `${year}-${String(index + 1).padStart(2, "0")}`);
}
