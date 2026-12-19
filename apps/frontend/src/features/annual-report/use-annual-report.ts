// Les requêtes du bilan : uniquement les lectures des écrans existants, avec leurs clés
// de cache quand elles en ont une (un écran déjà ouvert rend le bilan immédiat).
// Jamais `get_goals_insights` (Monte-Carlo de la retraite) ni la lecture des frais chez le
// fournisseur : le bilan ne déclenche aucun calcul lourd ni aucune écriture.
import { useQuery, type UseQueryResult } from "@tanstack/react-query";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";

import {
  calculatePerformanceSummaries,
  calculatePerformanceSummary,
  getGoals,
  getIncomeForecast,
  getIncomeSummary,
} from "@/adapters";
import { useEnvelopeFiscal } from "@/features/envelopes/use-envelope-fiscal";
import { useDebtRatio } from "@/features/financial-profile/hooks/use-financial-profile";
import type { CategoryMeta } from "@/features/spending/lib/category-rollup";
import { zonedCalendarDateBoundaryToDate } from "@/features/spending/lib/timezone";
import { useSpendingReport } from "@/features/spending/hooks/use-spending-report";
import { useSpendingSettings } from "@/features/spending/hooks/use-spending-settings";
import { useTreasuryReport } from "@/features/treasury/hooks/use-treasury-report";
import { useAccounts } from "@/hooks/use-accounts";
import { useNetWorth, useNetWorthHistory } from "@/hooks/use-alternative-assets";
import { useLookThroughExposure } from "@/hooks/use-look-through-exposure";
import { useTaxonomy } from "@/hooks/use-taxonomies";
import { AccountPurpose, PORTFOLIO_SCOPE_ID } from "@/lib/constants";
import { getNetWorthCategoryLabel } from "@/lib/net-worth-category-label";
import { QueryKeys } from "@/lib/query-keys";
import { getCategoryLabel } from "@/lib/taxonomy-labels";
import type { AccountScope, TaxonomyCategory } from "@/lib/types";

import {
  buildDebtSection,
  buildEnvelopesSection,
  buildExposureSection,
  buildGoalsSection,
  buildIncomeSection,
  buildNetWorthSection,
  buildPerformanceSection,
  buildSpendingSection,
  buildTreasurySection,
  type DebtSection,
  type EnvelopesSection,
  type ExposureSection,
  type GoalsSection,
  type IncomeSection,
  type NetWorthSection,
  type PerformanceSection,
  type SpendingSection,
  type TreasurySection,
} from "./report-sections";
import { yearOf, type ReportPeriod } from "./report-year";

const ALL_ACCOUNTS: AccountScope = { type: "all" };
const SPENDING_TAXONOMY = "spending_categories";

export const REPORT_SECTION_IDS = [
  "netWorth",
  "performance",
  "spending",
  "treasury",
  "income",
  "envelopes",
  "exposure",
  "goals",
  "debt",
] as const;
export type ReportSectionId = (typeof REPORT_SECTION_IDS)[number];

/** Pourquoi une section manque : en cours, sans données, en erreur, ou module éteint. */
export type SectionStatus = "loading" | "ready" | "empty" | "error" | "off";

export interface SectionState<T> {
  status: SectionStatus;
  data: T | null;
}

export interface AnnualReportData {
  netWorth: SectionState<NetWorthSection>;
  performance: SectionState<PerformanceSection>;
  spending: SectionState<SpendingSection>;
  treasury: SectionState<TreasurySection>;
  income: SectionState<IncomeSection>;
  envelopes: SectionState<EnvelopesSection>;
  exposure: SectionState<ExposureSection>;
  goals: SectionState<GoalsSection>;
  debt: SectionState<DebtSection>;
}

type QueryLike = Pick<UseQueryResult<unknown>, "isLoading" | "isError">;

/** L'état d'une section d'après ses requêtes et ce que son assemblage a rendu. */
export function sectionState<T>(
  queries: QueryLike[],
  data: T | null,
  enabled = true,
): SectionState<T> {
  if (!enabled) return { status: "off", data: null };
  if (queries.some((query) => query.isLoading)) return { status: "loading", data: null };
  if (data) return { status: "ready", data };
  if (queries.some((query) => query.isError)) return { status: "error", data: null };
  return { status: "empty", data: null };
}

/** Bornes RFC 3339 d'un jour à l'autre dans le fuseau de l'application, comme l'onglet Dépenses. */
function dayBounds(period: ReportPeriod, timezone?: string | null) {
  const parts = (iso: string) => ({
    year: Number(iso.slice(0, 4)),
    month: Number(iso.slice(5, 7)),
    day: Number(iso.slice(8, 10)),
  });
  return {
    startDate: zonedCalendarDateBoundaryToDate(
      parts(period.startDate),
      "start",
      timezone,
    ).toISOString(),
    endDate: zonedCalendarDateBoundaryToDate(parts(period.endDate), "end", timezone).toISOString(),
  };
}

export function useAnnualReport(params: {
  period: ReportPeriod;
  currency: string;
  timezone?: string | null;
}): AnnualReportData {
  const { period, currency, timezone } = params;
  const { t } = useTranslation();
  const { openingDate, endDate } = period;

  // Patrimoine net : du 31 décembre précédent (l'ouverture) au dernier jour ; la
  // ventilation au dernier jour.
  const history = useNetWorthHistory({ startDate: openingDate, endDate });
  const endSnapshot = useNetWorth({ date: endDate });

  // Performance : tout le portefeuille, puis chaque compte, d'une clôture à l'autre.
  const total = useQuery({
    queryKey: ["performanceSummary", "annual-report", PORTFOLIO_SCOPE_ID, openingDate, endDate],
    queryFn: () =>
      calculatePerformanceSummary({
        itemType: "account",
        itemId: PORTFOLIO_SCOPE_ID,
        startDate: openingDate,
        endDate,
        filter: ALL_ACCOUNTS,
      }),
  });
  // Les comptes qui ont une performance (titres, espèces, crypto), actifs ou fermés depuis
  // (l'an passé, un compte fermé détenait peut-être des titres) ; pas les archivés, que
  // l'application range hors de la vue.
  const accounts = useAccounts({ accountPurpose: AccountPurpose.PERFORMANCE, filterActive: false });
  const accountIds = useMemo(
    () => accounts.accounts.map((account) => account.id),
    [accounts.accounts],
  );
  // Le lot par compte attend le total : le serveur (un Raspberry Pi) ne calcule pas les
  // deux à la fois.
  const perAccount = useQuery({
    queryKey: ["performanceSummaries", "annual-report", accountIds, openingDate, endDate],
    queryFn: () =>
      calculatePerformanceSummaries(
        accountIds.map((id) => ({ accountIds: [id] })),
        openingDate,
        endDate,
      ),
    enabled: accountIds.length > 0 && total.isFetched,
  });

  // Dépenses et Trésorerie : seulement quand le module Dépenses est allumé.
  const spendingSettings = useSpendingSettings();
  const spendingOn = spendingSettings.isEnabled;
  const settingsQuery = useMemo(
    () => ({ isLoading: spendingSettings.isLoading, isError: !!spendingSettings.error }),
    [spendingSettings.isLoading, spendingSettings.error],
  );
  const bounds = useMemo(() => dayBounds(period, timezone), [period, timezone]);
  const spending = useSpendingReport(bounds, spendingOn);
  const taxonomy = useTaxonomy(spendingOn ? SPENDING_TAXONOMY : null);
  const treasury = useTreasuryReport(bounds, spendingOn);

  // Revenus passifs : reçus (écran Revenus) et prévus (les douze prochains mois).
  const income = useQuery({
    queryKey: [QueryKeys.INCOME_SUMMARY, ALL_ACCOUNTS],
    queryFn: () => getIncomeSummary(ALL_ACCOUNTS),
  });
  const forecast = useQuery({
    queryKey: [QueryKeys.INCOME_FORECAST, ALL_ACCOUNTS],
    queryFn: () => getIncomeForecast(ALL_ACCOUNTS),
  });

  // Situations du jour : enveloppes, exposition, objectifs, endettement.
  const envelopes = useEnvelopeFiscal();
  const exposure = useLookThroughExposure(ALL_ACCOUNTS);
  const goals = useQuery({ queryKey: [QueryKeys.GOALS], queryFn: getGoals });
  const debt = useDebtRatio();

  const categoriesMeta = useMemo(() => {
    const meta = new Map<string, CategoryMeta>();
    (taxonomy.data?.categories ?? []).forEach((category: TaxonomyCategory) => {
      meta.set(category.id, {
        name: getCategoryLabel(t, category.taxonomyId, category.id, category.name),
        color: category.color ?? null,
        icon: category.icon ?? null,
        parentId: category.parentId ?? null,
      });
    });
    return meta;
  }, [taxonomy.data?.categories, t]);

  return useMemo<AnnualReportData>(() => {
    const netWorth = buildNetWorthSection({
      history: history.data,
      endSnapshot: endSnapshot.data,
      currency: endSnapshot.data?.currency || currency,
      categoryLabel: (category, name) => getNetWorthCategoryLabel(t, category, name),
    });
    const performance = buildPerformanceSection({
      total: total.data,
      perAccount: perAccount.data,
      accounts: accounts.accounts,
      currency,
      totalLabel: t("report:performance.whole_portfolio"),
    });
    const spendingSection = buildSpendingSection({
      report: spending.data,
      categoriesMeta,
      uncategorizedLabel: t("spending:insightsPage.uncategorized"),
      year: period.year,
    });
    return {
      netWorth: sectionState([history], netWorth),
      performance: sectionState([total, accounts, perAccount], performance),
      spending: sectionState(
        [settingsQuery, spending, taxonomy],
        spendingSection,
        spendingOn || spendingSettings.isLoading,
      ),
      treasury: sectionState(
        [settingsQuery, treasury],
        buildTreasurySection(treasury.data, period),
        spendingOn || spendingSettings.isLoading,
      ),
      income: sectionState(
        [income, forecast],
        buildIncomeSection({
          summaries: income.data,
          forecast: forecast.data,
          year: period.year,
          currentYear: yearOf(period.asOf),
          currency,
        }),
      ),
      envelopes: sectionState([envelopes], buildEnvelopesSection(envelopes.data, period)),
      exposure: sectionState(
        [exposure],
        buildExposureSection({
          exposure: exposure.exposure,
          categoryLabel: (taxonomyId, id, name) => getCategoryLabel(t, taxonomyId, id, name),
        }),
      ),
      goals: sectionState([goals], buildGoalsSection(goals.data, currency)),
      debt: sectionState([debt], buildDebtSection(debt.data)),
    };
  }, [
    history,
    endSnapshot.data,
    total,
    perAccount,
    accounts,
    settingsQuery,
    spendingSettings.isLoading,
    spending,
    taxonomy,
    treasury,
    income,
    forecast,
    envelopes,
    exposure,
    goals,
    debt,
    categoriesMeta,
    currency,
    period,
    spendingOn,
    t,
  ]);
}
