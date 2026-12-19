// Assemblage des sections du bilan annuel à partir des réponses des écrans existants.
// Rien n'est recalculé autrement : chaque chiffre reprend le champ, ou l'aide, de l'écran
// qui l'affiche déjà (cité au-dessus de chaque fonction). Une section sans données rend
// `null` et le bilan la saute.

import type { AccountFiscal, FiscalOverview } from "@/features/envelopes/fiscal-types";
import { groupFiscalByEnvelope, NO_ENVELOPE } from "@/features/envelopes/fiscal-format";
import {
  debtState,
  listedLoans,
  type DebtState,
} from "@/features/financial-profile/lib/debt-ratio";
import type { DebtLoan, DebtRatio } from "@/features/financial-profile/types";
import { buildWhereItWentRows, type CategoryMeta } from "@/features/spending/lib/category-rollup";
import type { MonthlyReport } from "@/features/spending/types/report";
import type { TreasuryReport } from "@/features/treasury/types";
import {
  exposureConcentration,
  isSyntheticCategory,
  type ExposureConcentration,
} from "@/lib/exposure";
import { performancePeriodPnl, performanceViewReturn } from "@/lib/performance";
import { isValuationComplete } from "@/lib/valuation";
import type {
  Account,
  EnvelopeType,
  ExposureBreakdown,
  Goal,
  GoalHealth,
  GoalLifecycle,
  IncomeSummary,
  LookThroughExposure,
  NetWorthHistoryPoint,
  NetWorthResponse,
  PassiveIncomeForecast,
  PerformanceResult,
  PerformanceSummaryMap,
} from "@/lib/types";
import {
  computeVelocity,
  deriveChange,
  parseHistory,
  seriesFor,
  type Change,
  type Velocity,
} from "@/pages/net-worth/components/utils";
import { performanceSummaryScopeKey } from "@/adapters";

import { monthsOfYear, type ReportPeriod } from "./report-year";

const finite = (value: number | null | undefined): number | null =>
  value != null && Number.isFinite(Number(value)) ? Number(value) : null;

/* ------------------------------------------------------------------ Patrimoine net */

export interface NetWorthPoint {
  date: string;
  value: number;
}

export interface NetWorthCategoryRow {
  key: string;
  label: string;
  start: number;
  end: number;
  change: Change;
}

export interface NetWorthSection {
  currency: string;
  start: NetWorthPoint;
  end: NetWorthPoint;
  change: Change;
  /** Le pourcentage n'a de sens que d'un patrimoine positif à un autre (écran Valeur nette). */
  showPercent: boolean;
  assets: number;
  liabilities: number;
  /** Le premier point (ouverture) puis le dernier de chaque mois. */
  curve: NetWorthPoint[];
  categories: NetWorthCategoryRow[];
  liabilitiesChange: Change;
  liabilitiesStart: number;
  velocity: Velocity | null;
  /**
   * Les jours dont la valorisation est incomplète (un cours ou un taux de change manque) :
   * laissés de côté, comme l'écran Valeur nette qui les signale « À vérifier ».
   */
  incompleteDays: number;
  /** Les paires de devises sans taux sur l'année, `EUR → USD`. */
  missingFx: string[];
}

/**
 * Le patrimoine se ventile par catégorie d'actifs ; les autres clés de la ventilation
 * de l'historique sont les dettes, une par emprunt ou carte (`net_worth_service.rs`).
 */
const ASSET_CATEGORY_KEYS = new Set([
  "cash",
  "investments",
  "properties",
  "vehicles",
  "collectibles",
  "preciousMetals",
  "otherAssets",
]);

/**
 * L'écran Valeur nette (`net-worth-content.tsx`) : historique lu par `parseHistory`,
 * variation par `deriveChange` entre le premier et le dernier point, catégories par
 * `seriesFor`, origine de la variation par `computeVelocity`. L'historique part du
 * 31 décembre précédent : la clôture d'une année est l'ouverture de la suivante.
 * Un jour mal valorisé (total inconnu) est écarté et compté, pas une raison de taire
 * toute l'année.
 */
export function buildNetWorthSection(params: {
  history: NetWorthHistoryPoint[] | undefined;
  endSnapshot: NetWorthResponse | undefined;
  currency: string;
  categoryLabel: (category: string, name: string) => string;
}): NetWorthSection | null {
  const history = params.history ?? [];
  const complete = history.filter((point) => isValuationComplete(point.valueStatus));
  const parsed = parseHistory(complete);
  if (parsed.length < 2) return null;
  const first = parsed[0];
  const last = parsed[parsed.length - 1];
  const netWorthSeries = parsed.map((point) => point.netWorth);
  const change = deriveChange(netWorthSeries, false);

  const curve: NetWorthPoint[] = [{ date: first.date, value: first.netWorth }];
  const lastOfMonth = new Map<string, NetWorthPoint>();
  for (const point of parsed.slice(1)) {
    lastOfMonth.set(point.date.slice(0, 7), { date: point.date, value: point.netWorth });
  }
  curve.push(...lastOfMonth.values());

  // Les catégories présentes à l'ouverture ou à la clôture : une catégorie vendue dans
  // l'année garde sa ligne, et la colonne d'ouverture fait le total de l'ouverture.
  const names = new Map(
    (params.endSnapshot?.assets.breakdown ?? []).map((item) => [item.category, item.name]),
  );
  const keys = new Set(
    [...Object.keys(first.breakdown), ...Object.keys(last.breakdown), ...names.keys()].filter(
      (key) => ASSET_CATEGORY_KEYS.has(key),
    ),
  );
  const categories: NetWorthCategoryRow[] = [...keys]
    .map((key) => {
      const series = seriesFor(parsed, key);
      return {
        key,
        label: params.categoryLabel(key, names.get(key) ?? key),
        start: series[0] ?? 0,
        end: series[series.length - 1] ?? 0,
        change: deriveChange(series, false),
      };
    })
    .filter((row) => Math.abs(row.start) >= 1 || Math.abs(row.end) >= 1)
    .sort((a, b) => b.end - a.end);

  const missingFx = [
    ...new Set(
      history.flatMap((point) =>
        (point.missingFx ?? []).map((issue) => `${issue.fromCurrency} → ${issue.toCurrency}`),
      ),
    ),
  ];

  return {
    currency: params.currency,
    start: { date: first.date, value: first.netWorth },
    end: { date: last.date, value: last.netWorth },
    change,
    showPercent: first.netWorth > 0 && last.netWorth >= 0 && change.percent !== null,
    assets: last.totalAssets,
    liabilities: last.totalLiabilities,
    liabilitiesStart: first.totalLiabilities,
    liabilitiesChange: deriveChange(
      parsed.map((point) => point.totalLiabilities),
      true,
    ),
    curve,
    categories,
    velocity: computeVelocity(parsed),
    incompleteDays: history.length - complete.length,
    missingFx,
  };
}

/* ------------------------------------------------------------------ Performance */

export interface PerformanceRow {
  id: string;
  name: string;
  /** Rendement pondéré par le temps, ratio ; le retour sur investissement quand `twrIsRoi`. */
  twr: number | null;
  /**
   * Le TWR n'existe pas pour la portée (compte suivi par positions, portefeuille mixte) :
   * `twr` porte le retour sur investissement, à nommer comme tel.
   */
  twrIsRoi: boolean;
  /** Rendement pondéré par les flux (TRI de la période), ratio. */
  mwr: number | null;
  /** Gain de la période, devise de base. */
  gain: number | null;
}

export interface PerformanceSection {
  currency: string;
  total: PerformanceRow & { volatility: number | null; maxDrawdown: number | null };
  accounts: PerformanceRow[];
}

/**
 * Les vues de rendement de la v3.14 : TWR = `returns.twr` ; quand la portée ne le permet
 * pas (un compte suivi par positions, un portefeuille mixte), le rendement sur le coût
 * (`returns.returnOnCost`) en tient lieu, comme `presentedReturn` le fait à l'écran
 * Performance ; MWR = `returns.moneyWeighted` (la période, jamais l'annualisé) ;
 * gain = `performancePeriodPnl`.
 */
export function performanceRow(
  id: string,
  name: string,
  result: PerformanceResult,
): PerformanceRow {
  const twr = performanceViewReturn(result, "twr");
  const roi = twr == null ? performanceViewReturn(result, "returnOnCost") : null;
  return {
    id,
    name,
    twr: twr ?? roi,
    twrIsRoi: roi != null,
    mwr: performanceViewReturn(result, "moneyWeighted"),
    gain: performancePeriodPnl(result),
  };
}

/** Un compte qui n'a rien gagné ni perdu sur l'année (ou rien détenu) n'apporte rien au bilan. */
const hasFigure = (row: PerformanceRow) =>
  [row.twr, row.mwr, row.gain].some((value) => value != null && Math.abs(value) >= 0.005);

export function buildPerformanceSection(params: {
  total: PerformanceResult | undefined;
  perAccount: PerformanceSummaryMap | undefined;
  accounts: Account[];
  currency: string;
  totalLabel: string;
}): PerformanceSection | null {
  if (!params.total || params.total.dataQuality?.status === "noData") return null;
  const total = performanceRow("total", params.totalLabel, params.total);
  if (!hasFigure(total)) return null;
  const accounts = params.accounts
    .map((account) => {
      const result = params.perAccount?.[performanceSummaryScopeKey([account.id])];
      return result && result.dataQuality?.status !== "noData"
        ? performanceRow(account.id, account.name, result)
        : null;
    })
    .filter((row): row is PerformanceRow => row !== null && hasFigure(row))
    .sort((a, b) => (b.gain ?? -Infinity) - (a.gain ?? -Infinity));
  return {
    currency: params.total.scope?.currency || params.currency,
    total: {
      ...total,
      volatility: finite(params.total.risk?.volatility),
      maxDrawdown: finite(params.total.risk?.maxDrawdown),
    },
    accounts,
  };
}

/* ------------------------------------------------------------------ Dépenses */

export interface SpendingCategoryRow {
  id: string;
  name: string;
  amount: number;
  /** Part des dépenses de l'année, 0–1. */
  share: number;
}

export interface MonthFlow {
  month: string;
  spent: number;
  income: number;
}

export interface SpendingSection {
  currency: string;
  spent: number;
  income: number;
  saved: number;
  /** (revenus − dépenses) / revenus, la carte « Taux d'épargne » de l'onglet Dépenses. */
  savingsRate: number | null;
  categories: SpendingCategoryRow[];
  /** Ce qui reste après les premières catégories. */
  other: number;
  months: MonthFlow[];
}

export const TOP_SPENDING_CATEGORIES = 7;

/**
 * L'onglet Dépenses du tableau de bord : le rapport `get_spending_report` de l'année,
 * catégories regroupées au premier niveau par `buildWhereItWentRows`, taux d'épargne de
 * `period-comparison-card.tsx`, mois par addition des jours du rapport (`byDay`).
 */
export function buildSpendingSection(params: {
  report: MonthlyReport | undefined;
  categoriesMeta: Map<string, CategoryMeta>;
  uncategorizedLabel: string;
  year: number;
}): SpendingSection | null {
  const report = params.report;
  if (!report) return null;
  const { income, outflow, saved } = report.current;
  if (income === 0 && outflow === 0) return null;

  const rows = buildWhereItWentRows({
    spendingBreakdown: report.spendingBreakdown,
    priorSpendingBreakdown: [],
    categoriesMeta: params.categoriesMeta,
    totalSaved: 0,
    priorSaved: 0,
    uncategorizedLabel: params.uncategorizedLabel,
    savingsLabel: "",
  });
  const total = rows.reduce((sum, row) => sum + row.amount, 0);
  const top = rows.slice(0, TOP_SPENDING_CATEGORIES).map((row) => ({
    id: row.id,
    name: row.name,
    amount: row.amount,
    share: total > 0 ? row.amount / total : 0,
  }));
  const other = rows.slice(TOP_SPENDING_CATEGORIES).reduce((sum, row) => sum + row.amount, 0);

  const byMonth = new Map<string, MonthFlow>(
    monthsOfYear(params.year).map((month) => [month, { month, spent: 0, income: 0 }]),
  );
  for (const day of report.byDay ?? []) {
    const bucket = byMonth.get(day.date.slice(0, 7));
    if (!bucket) continue;
    bucket.spent += day.outflow;
    bucket.income += day.income;
  }

  return {
    currency: report.baseCurrency,
    spent: outflow,
    income,
    saved: saved - (report.current.fromSavings ?? 0),
    savingsRate: income > 0 ? (income - outflow) / income : null,
    categories: top,
    other,
    months: [...byMonth.values()],
  };
}

/* ------------------------------------------------------------------ Trésorerie */

export interface TreasurySection {
  currency: string;
  monthsCovered: number | null;
  cash: number;
  averageMonthlySpending: number;
  averageFrom: string | null;
  averageTo: string | null;
  openingBalance: number;
  closingBalance: number;
  /** Le jour où la réserve est mesurée : fin d'année, ou aujourd'hui pour l'année en cours. */
  measuredOn: string;
}

/**
 * La carte « Réserve » de l'onglet Trésorerie : le rapport de l'année mesure la réserve
 * à son dernier jour (`reserve.monthsCovered`, `cash`, `averageMonthlySpending`).
 */
export function buildTreasurySection(
  report: TreasuryReport | undefined,
  period: ReportPeriod,
): TreasurySection | null {
  if (!report || report.accountIds.length === 0) return null;
  const reserve = report.reserve;
  const measuredOn = reserve.history[reserve.history.length - 1]?.date ?? period.endDate;
  return {
    currency: report.baseCurrency,
    monthsCovered: finite(reserve.monthsCovered),
    cash: reserve.cash,
    averageMonthlySpending: reserve.averageMonthlySpending,
    averageFrom: reserve.averageFrom,
    averageTo: reserve.averageTo,
    openingBalance: report.openingBalance,
    closingBalance: report.closingBalance,
    measuredOn,
  };
}

/* ------------------------------------------------------------------ Revenus passifs */

export interface IncomeSection {
  currency: string;
  received: number;
  dividends: number | null;
  interest: number | null;
  months: { month: string; amount: number }[];
  /**
   * Devises sans taux de change. Le résumé de la période les donne pour l'année ; une
   * année plus ancienne ne se lit que dans l'historique entier (`ALL`), qui ne dit pas
   * de quelle année elles viennent : `unconvertedScope` le précise.
   */
  unconvertedCurrencies: string[];
  unconvertedScope: "year" | "history";
  forecast: {
    currency: string;
    total: number;
    confirmed: number;
    startDate: string;
    endDate: string;
  } | null;
}

/**
 * L'écran Revenus : le résumé de la période (`YTD`, `LAST_YEAR`, `TWO_YEARS_AGO`) quand
 * l'année en a un, sinon les mois de l'année pris dans `ALL` (la ventilation par type
 * n'existe alors pas). Prévision : `total` et `confirmedTotal` de `get_income_forecast`.
 */
export function buildIncomeSection(params: {
  summaries: IncomeSummary[] | undefined;
  forecast: PassiveIncomeForecast | undefined;
  year: number;
  currentYear: number;
  currency: string;
}): IncomeSection | null {
  const periodName =
    params.year === params.currentYear
      ? "YTD"
      : params.year === params.currentYear - 1
        ? "LAST_YEAR"
        : params.year === params.currentYear - 2
          ? "TWO_YEARS_AGO"
          : null;
  const period = periodName ? params.summaries?.find((s) => s.period === periodName) : undefined;
  const all = params.summaries?.find((s) => s.period === "ALL");
  const source = period ?? all;
  const prefix = `${params.year}-`;
  const months = monthsOfYear(params.year).map((month) => ({
    month,
    amount: finite(source?.byMonth?.[month]) ?? 0,
  }));
  const received = period
    ? period.totalIncome
    : Object.entries(all?.byMonth ?? {})
        .filter(([month]) => month.startsWith(prefix))
        .reduce((sum, [, amount]) => sum + (finite(amount) ?? 0), 0);

  const forecast =
    params.forecast && params.forecast.total > 0
      ? {
          currency: params.forecast.baseCurrency,
          total: params.forecast.total,
          confirmed: params.forecast.confirmedTotal,
          startDate: params.forecast.startDate,
          endDate: params.forecast.endDate,
        }
      : null;

  if (received <= 0 && !forecast) return null;
  return {
    currency: source?.currency || params.currency,
    received,
    dividends: period ? (period.byType?.DIVIDEND ?? 0) : null,
    interest: period ? (period.byType?.INTEREST ?? 0) : null,
    months,
    unconvertedCurrencies: source?.unconvertedCurrencies ?? [],
    unconvertedScope: period ? "year" : "history",
    forecast,
  };
}

/* ------------------------------------------------------------------ Enveloppes */

export interface EnvelopeRow {
  key: EnvelopeType;
  accountCount: number;
  value: number;
  latentTax: number;
  /** Un compte de l'enveloppe est imposé à la sortie sans calcul (le PER). */
  taxNotComputed: boolean;
  yearlyFees: number;
}

/** Franchi pendant l'année, franchi depuis (bilan d'une année passée), ou encore à venir. */
export type MilestoneState = "reachedInYear" | "reachedSince" | "upcoming";

export interface MilestoneRow {
  accountId: string;
  accountName: string;
  envelopeType: EnvelopeType;
  years: number;
  date: string;
  state: MilestoneState;
}

export interface EnvelopesSection {
  currency: string;
  asOf: string;
  rows: EnvelopeRow[];
  totals: { value: number; latentTax: number; yearlyFees: number };
  milestones: MilestoneRow[];
}

/**
 * L'onglet Analyses › Enveloppes : comptes groupés par `groupFiscalByEnvelope`, totaux du
 * serveur (`totals`). Jalons d'ancienneté : `seniority.milestone` du serveur, rangé
 * selon l'année du bilan (atteint pendant l'année, ou encore à venir).
 */
export function buildEnvelopesSection(
  overview: FiscalOverview | undefined,
  period: ReportPeriod,
): EnvelopesSection | null {
  const accounts = overview?.accounts.filter((account) => account.envelopeType) ?? [];
  if (!overview || accounts.length === 0) return null;
  const rows: EnvelopeRow[] = groupFiscalByEnvelope(accounts)
    .filter((group): group is typeof group & { key: EnvelopeType } => group.key !== NO_ENVELOPE)
    .map((group) => ({
      key: group.key,
      accountCount: group.accounts.length,
      value: group.value,
      latentTax: group.latentTax,
      taxNotComputed: group.accounts.some(
        (account: AccountFiscal) => account.tax?.regime === "AT_EXIT_NOT_COMPUTED",
      ),
      yearlyFees: group.yearlyFees,
    }));

  const milestones: MilestoneRow[] = [];
  for (const account of accounts) {
    const milestone = account.seniority?.milestone;
    if (!milestone || !account.envelopeType) continue;
    // Un jalon franchi avant l'année n'a plus rien à dire dans son bilan.
    if (milestone.date < period.startDate) continue;
    milestones.push({
      accountId: account.account.id,
      accountName: account.account.name,
      envelopeType: account.envelopeType,
      years: milestone.years,
      date: milestone.date,
      state:
        milestone.date > period.asOf
          ? "upcoming"
          : milestone.date <= period.yearEnd
            ? "reachedInYear"
            : "reachedSince",
    });
  }
  milestones.sort((a, b) => a.date.localeCompare(b.date));

  return {
    currency: overview.currency,
    asOf: overview.today,
    rows,
    totals: {
      value: overview.totals.value,
      latentTax: overview.totals.latentTax,
      yearlyFees: overview.totals.yearlyFees,
    },
    milestones,
  };
}

/* ------------------------------------------------------------------ Exposition */

export interface ExposureRow {
  id: string;
  name: string;
  /** 0–100, comme l'écran Analyses. */
  percentage: number;
}

export interface ExposureSection {
  currency: string;
  totalValue: number;
  countries: ExposureRow[];
  sectors: ExposureRow[];
  countryConcentration: ExposureConcentration | null;
  sectorConcentration: ExposureConcentration | null;
}

export const TOP_EXPOSURE_ROWS = 5;

/**
 * Analyses › Vue d'ensemble : `get_look_through_exposure`, cinq premières lignes réelles
 * (comme `collapseWeights`), concentration par `exposureConcentration`.
 */
export function buildExposureSection(params: {
  exposure: LookThroughExposure | undefined;
  categoryLabel: (taxonomyId: string, categoryId: string, name: string) => string;
}): ExposureSection | null {
  const exposure = params.exposure;
  if (!exposure || !(exposure.totalValue > 0)) return null;
  const top = (breakdown: ExposureBreakdown | undefined): ExposureRow[] =>
    (breakdown?.categories ?? [])
      .filter((category) => !isSyntheticCategory(category.categoryId) && category.value > 0)
      .slice(0, TOP_EXPOSURE_ROWS)
      .map((category) => ({
        id: category.categoryId,
        name: params.categoryLabel(
          breakdown?.taxonomyId ?? "",
          category.categoryId,
          category.categoryName,
        ),
        percentage: category.percentage,
      }));
  const concentration = (breakdown: ExposureBreakdown | undefined) => {
    const value = exposureConcentration(breakdown, exposure.totalValue);
    if (!value?.largest || !breakdown) return value;
    const { id, name } = value.largest;
    return {
      ...value,
      largest: { ...value.largest, name: params.categoryLabel(breakdown.taxonomyId, id, name) },
    };
  };
  const countries = top(exposure.countries);
  const sectors = top(exposure.sectors);
  if (countries.length === 0 && sectors.length === 0) return null;
  return {
    currency: exposure.currency,
    totalValue: exposure.totalValue,
    countries,
    sectors,
    countryConcentration: concentration(exposure.countries),
    sectorConcentration: concentration(exposure.sectors),
  };
}

/* ------------------------------------------------------------------ Objectifs */

export interface GoalRow {
  id: string;
  title: string;
  goalType: Goal["goalType"];
  lifecycle: GoalLifecycle;
  health: GoalHealth;
  /** 0–1, `null` sans valeur suivie. */
  progress: number | null;
  current: number | null;
  target: number | null;
  currency: string;
  deadline: string | null;
}

export interface GoalsSection {
  goals: GoalRow[];
}

/**
 * La carte Objectifs du tableau de bord (`pages/dashboard/goals.tsx`) : le résumé
 * enregistré de `get_goals` (jamais le Monte-Carlo de la retraite), progression bornée à
 * 0–1, cible `summaryTargetAmount ?? targetAmount`, échéance `targetDate ?? projetée`.
 */
export function buildGoalsSection(
  goals: Goal[] | undefined,
  currency: string,
): GoalsSection | null {
  const kept = (goals ?? []).filter((goal) => goal.statusLifecycle !== "archived");
  if (kept.length === 0) return null;
  const order = (goal: Goal) => (goal.statusLifecycle === "active" ? 0 : 1);
  return {
    goals: [...kept]
      .sort(
        (a, b) => order(a) - order(b) || a.priority - b.priority || a.title.localeCompare(b.title),
      )
      .map((goal) => ({
        id: goal.id,
        title: goal.title,
        goalType: goal.goalType,
        lifecycle: goal.statusLifecycle,
        health: goal.statusHealth,
        progress:
          goal.summaryCurrentValue == null
            ? null
            : Math.min(1, Math.max(0, finite(goal.summaryProgress) ?? 0)),
        current: finite(goal.summaryCurrentValue),
        target: finite(goal.summaryTargetAmount ?? goal.targetAmount),
        currency: goal.currency || currency,
        deadline: goal.targetDate ?? goal.projectedCompletionDate ?? null,
      })),
  };
}

/* ------------------------------------------------------------------ Endettement */

export interface DebtSection {
  currency: string;
  state: DebtState;
  ratio: number | null;
  reference: number;
  monthlyPayments: number;
  remainingCapital: number;
  loans: DebtLoan[];
}

/** La carte « Taux d'endettement » (Passifs) : `get_debt_ratio`, `debtState`, `listedLoans`. */
export function buildDebtSection(debt: DebtRatio | undefined): DebtSection | null {
  if (!debt) return null;
  const state = debtState(debt);
  if (state === "none") return null;
  return {
    currency: debt.baseCurrency,
    state,
    ratio: finite(debt.ratio),
    reference: debt.reference,
    monthlyPayments: debt.monthlyPayments,
    remainingCapital: debt.remainingCapital,
    loans: listedLoans(debt),
  };
}
