// « Bilan patrimonial » : un document annuel que l'application met en page elle-même et
// que le dialogue d'impression du navigateur (ou de l'application) enregistre en PDF.
// Page autonome, sans la navigation de l'application, à l'écran comme sur papier.
import { PrinterIcon } from "@phosphor-icons/react/dist/csr/Printer";
import { Button, Icons } from "@wealthfolio/ui";
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@wealthfolio/ui/components/ui/alert-dialog";
import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import { flushSync } from "react-dom";
import { useTranslation } from "react-i18next";
import { useNavigate, useSearchParams } from "react-router-dom";

import { formatZonedDateKey } from "@/features/spending/lib/timezone";
import { useBalancePrivacy } from "@/hooks/use-balance-privacy";
import { useSettingsContext } from "@/lib/settings-provider";

import "./annual-report.css";
import { ReportAmountsHiddenProvider } from "./report-amounts-hidden";
import { useReportFormat } from "./report-format";
import { ReportYearSelect } from "./report-year-select";
import {
  DebtView,
  EnvelopesView,
  ExposureView,
  GoalsView,
  IncomeView,
  Kpi,
  NetWorthView,
  PerformanceView,
  SpendingView,
  TreasuryView,
} from "./report-section-views";
import {
  ANNUAL_REPORT_YEAR_PARAM,
  reportPeriod,
  resolveReportYear,
  selectableYears,
  type ReportPeriod,
} from "./report-year";
import { useCanPrint } from "./use-can-print";
import { useReportStart } from "./use-report-start";
import {
  REPORT_SECTION_IDS,
  useAnnualReport,
  type AnnualReportData,
  type ReportSectionId,
} from "./use-annual-report";

/** Les chapitres : chacun commence une nouvelle page à l'impression. */
const CHAPTERS: { id: string; sections: ReportSectionId[] }[] = [
  { id: "wealth", sections: ["netWorth", "performance"] },
  { id: "flows", sections: ["spending", "treasury", "income"] },
  { id: "structure", sections: ["envelopes", "exposure"] },
  { id: "projects", sections: ["goals", "debt"] },
];

/** Le temps laissé au dialogue de confirmation pour disparaître avant l'impression. */
const PRINT_DELAY_MS = 200;

/** Les sections datées de l'année ; sans aucune d'elles, il n'y a pas encore de bilan. */
const YEAR_SECTIONS: ReportSectionId[] = [
  "netWorth",
  "performance",
  "spending",
  "treasury",
  "income",
];

export default function AnnualReportPage() {
  const { settings } = useSettingsContext();
  const todayISO = formatZonedDateKey(new Date(), settings?.timezone);
  const start = useReportStart();
  // Les années dépendent de la première opération : rien ne se lit avant de la connaître.
  if (start.isLoading) return <div className="bilan-screen" aria-busy="true" />;
  return <AnnualReport todayISO={todayISO} startDate={start.startDate} />;
}

function AnnualReport({ todayISO, startDate }: { todayISO: string; startDate: string | null }) {
  const { t, i18n } = useTranslation();
  const navigate = useNavigate();
  const [searchParams, setSearchParams] = useSearchParams();
  const { settings } = useSettingsContext();
  const timezone = settings?.timezone;
  const currency = settings?.baseCurrency ?? "USD";
  const year = resolveReportYear(searchParams.get(ANNUAL_REPORT_YEAR_PARAM), todayISO, startDate);
  const period = useMemo(() => reportPeriod(year, todayISO), [year, todayISO]);
  const years = selectableYears(todayISO, startDate);
  const data = useAnnualReport({ period, currency, timezone });
  const canPrint = useCanPrint();

  const { isBalanceHidden } = useBalancePrivacy();
  const [revealForPrint, setRevealForPrint] = useState(false);
  const [askPrivacy, setAskPrivacy] = useState(false);
  const amountsHidden = isBalanceHidden && !revealForPrint;

  const sectionCount = REPORT_SECTION_IDS.length;
  const settled = REPORT_SECTION_IDS.filter((id) => data[id].status !== "loading").length;
  const ready = settled === sectionCount;
  const pending = REPORT_SECTION_IDS.filter((id) => data[id].status === "loading");
  const empty = ready && YEAR_SECTIONS.every((id) => data[id].status !== "ready");

  useEffect(() => {
    const previous = document.title;
    document.title = t("report:document_title", { year });
    return () => {
      document.title = previous;
    };
  }, [t, year]);

  useEffect(() => {
    const reset = () => setRevealForPrint(false);
    window.addEventListener("afterprint", reset);
    return () => window.removeEventListener("afterprint", reset);
  }, []);

  const print = useCallback((reveal: boolean) => {
    flushSync(() => {
      setAskPrivacy(false);
      setRevealForPrint(reveal);
    });
    window.setTimeout(() => {
      try {
        window.print();
      } finally {
        // `print()` rend la main une fois le dialogue fermé ; `afterprint` ne vient pas
        // partout (certaines vues web d'application) : les montants se cachent dès le retour.
        setRevealForPrint(false);
      }
    }, PRINT_DELAY_MS);
  }, []);

  const onPrint = () => (isBalanceHidden ? setAskPrivacy(true) : print(false));

  const goBack = () => {
    const index = (window.history.state as { idx?: number } | null)?.idx ?? 0;
    if (index > 0) navigate(-1);
    else navigate("/");
  };

  const pageCss = useMemo(() => {
    const footer = JSON.stringify(t("report:page_footer", { year }));
    // Dans `@media print` : la règle ne concerne que le papier (et jsdom ne la lit pas).
    return `@media print { @page { size: A4; margin: 14mm 14mm 16mm 14mm;
  @bottom-left { content: ${footer}; font: 7.5pt system-ui, sans-serif; color: #555; }
  @bottom-right { content: counter(page) " / " counter(pages); font: 7.5pt system-ui, sans-serif; color: #555; } } }`;
  }, [t, year]);

  return (
    <div className="bilan-screen" lang={i18n.language} dir={i18n.dir()}>
      <style>{pageCss}</style>
      <div className="bilan-toolbar bilan-no-print">
        <Button variant="ghost" size="sm" onClick={goBack}>
          <Icons.ArrowLeft className="size-4" aria-hidden />
          {t("report:toolbar.back")}
        </Button>
        <div className="bilan-toolbar-title">{t("report:title")}</div>
        <div className="bilan-toolbar-actions">
          <ReportYearSelect
            year={year}
            years={years}
            todayISO={todayISO}
            ariaLabel={t("report:toolbar.year")}
            onChange={(next) =>
              setSearchParams({ [ANNUAL_REPORT_YEAR_PARAM]: String(next) }, { replace: true })
            }
          />
          {canPrint ? (
            <Button
              size="sm"
              onClick={onPrint}
              disabled={!ready || empty}
              aria-label={t("report:toolbar.print")}
              title={t("report:toolbar.print")}
              data-testid="bilan-print"
            >
              <PrinterIcon className="size-4" weight="duotone" aria-hidden />
              <span className="bilan-print-label">{t("report:toolbar.print")}</span>
            </Button>
          ) : null}
        </div>
      </div>

      <div className="bilan-notices bilan-no-print">
        {!ready ? (
          <p className="bilan-notice" role="status">
            {t("report:loading", { done: settled, total: sectionCount })}
            <span className="bilan-notice-detail" data-testid="bilan-pending">
              {t("report:loading_pending", {
                sections: pending.map((id) => t(`report:sections.${id}`)).join(", "),
              })}
            </span>
          </p>
        ) : null}
        {isBalanceHidden ? <p className="bilan-notice">{t("report:privacy.notice")}</p> : null}
        {ready && !empty ? <MissingSections data={data} /> : null}
      </div>

      {empty ? (
        <div className="bilan-sheet bilan-empty" data-testid="bilan-empty">
          <div className="bilan-cover-kicker">{t("report:title")}</div>
          <h1 className="bilan-cover-year">{period.year}</h1>
          <p>{t("report:cover.empty")}</p>
        </div>
      ) : (
        <ReportAmountsHiddenProvider hidden={amountsHidden}>
          <ReportDocument data={data} period={period} currency={currency} />
        </ReportAmountsHiddenProvider>
      )}

      <AlertDialog open={askPrivacy} onOpenChange={setAskPrivacy}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{t("report:privacy.dialog_title")}</AlertDialogTitle>
            <AlertDialogDescription>{t("report:privacy.dialog_body")}</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>{t("report:privacy.cancel")}</AlertDialogCancel>
            <Button variant="outline" onClick={() => print(false)} data-testid="bilan-print-hidden">
              {t("report:privacy.print_hidden")}
            </Button>
            <Button onClick={() => print(true)} data-testid="bilan-print-revealed">
              {t("report:privacy.print_revealed")}
            </Button>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}

function MissingSections({ data }: { data: AnnualReportData }) {
  const { t } = useTranslation();
  const missing = REPORT_SECTION_IDS.filter((id) => data[id].status !== "ready");
  if (missing.length === 0) return null;
  return (
    <div className="bilan-notice" data-testid="bilan-missing">
      <strong>{t("report:missing.title")}</strong>
      <ul>
        {missing.map((id) => (
          <li key={id}>
            {t(`report:sections.${id}`)} — {t(`report:missing.reason.${data[id].status}`)}
          </li>
        ))}
      </ul>
    </div>
  );
}

export function ReportDocument({
  data,
  period,
  currency,
}: {
  data: AnnualReportData;
  period: ReportPeriod;
  currency: string;
}) {
  const { t } = useTranslation();
  const view: Record<ReportSectionId, ReactNode> = {
    netWorth: data.netWorth.data ? (
      <NetWorthView data={data.netWorth.data} period={period} />
    ) : null,
    performance: data.performance.data ? <PerformanceView data={data.performance.data} /> : null,
    spending: data.spending.data ? (
      <SpendingView data={data.spending.data} period={period} />
    ) : null,
    treasury: data.treasury.data ? <TreasuryView data={data.treasury.data} /> : null,
    income: data.income.data ? <IncomeView data={data.income.data} period={period} /> : null,
    envelopes: data.envelopes.data ? (
      <EnvelopesView data={data.envelopes.data} period={period} />
    ) : null,
    exposure: data.exposure.data ? (
      <ExposureView data={data.exposure.data} asOf={period.asOf} />
    ) : null,
    goals: data.goals.data ? <GoalsView data={data.goals.data} asOf={period.asOf} /> : null,
    debt: data.debt.data ? <DebtView data={data.debt.data} asOf={period.asOf} /> : null,
  };
  const included = REPORT_SECTION_IDS.filter((id) => view[id] != null);

  return (
    <article className="bilan-sheet" data-testid="bilan-sheet">
      <Cover data={data} period={period} currency={currency} included={included} />
      {CHAPTERS.map((chapter) => {
        const sections = chapter.sections.filter((id) => view[id] != null);
        if (sections.length === 0) return null;
        return (
          <div key={chapter.id} className="bilan-chapter" data-chapter={chapter.id}>
            <div className="bilan-chapter-title">{t(`report:chapters.${chapter.id}`)}</div>
            {sections.map((id) => (
              <div key={id}>{view[id]}</div>
            ))}
          </div>
        );
      })}
      <Notes data={data} included={included} />
    </article>
  );
}

function Cover({
  data,
  period,
  currency,
  included,
}: {
  data: AnnualReportData;
  period: ReportPeriod;
  currency: string;
  included: ReportSectionId[];
}) {
  const { t } = useTranslation();
  const f = useReportFormat();
  const nw = data.netWorth.data;
  const perf = data.performance.data;
  const spending = data.spending.data;
  const income = data.income.data;
  const treasury = data.treasury.data;
  const keyFigures: { key: string; label: string; value: string; sub?: string }[] = [];
  if (nw) {
    keyFigures.push({
      key: "net_worth",
      label: t("report:cover.net_worth", { date: f.date(nw.end.date) }),
      value: f.money(nw.end.value, nw.currency),
      sub: nw.showPercent
        ? `${f.money(nw.change.amount, nw.currency, { signed: true })} · ${f.percent(nw.change.percent, { signed: true })}`
        : f.money(nw.change.amount, nw.currency, { signed: true }),
    });
  }
  if (perf?.total.twr != null) {
    keyFigures.push({
      key: "twr",
      label: perf.total.twrIsRoi
        ? t("report:cover.performance_roi")
        : t("report:cover.performance"),
      value: f.percent(perf.total.twr, { signed: true }),
      sub:
        perf.total.gain != null
          ? f.money(perf.total.gain, perf.currency, { signed: true })
          : undefined,
    });
  }
  if (spending?.savingsRate != null) {
    keyFigures.push({
      key: "savings",
      label: t("report:cover.savings_rate"),
      value: f.percent(spending.savingsRate),
      sub: t("report:cover.spent", { amount: f.money(spending.spent, spending.currency) }),
    });
  }
  if (income && income.received > 0) {
    keyFigures.push({
      key: "income",
      label: t("report:cover.passive_income"),
      value: f.money(income.received, income.currency),
    });
  }
  if (treasury?.monthsCovered != null) {
    keyFigures.push({
      key: "reserve",
      label: t("report:cover.reserve"),
      value: t("report:treasury.reserve_value", { months: f.decimal(treasury.monthsCovered) }),
    });
  }

  return (
    <section className="bilan-cover" aria-labelledby="bilan-cover-title">
      <div className="bilan-cover-kicker">{t("report:title")}</div>
      <h1 id="bilan-cover-title" className="bilan-cover-year" data-testid="bilan-year">
        {period.year}
      </h1>
      <div className="bilan-cover-meta">
        {period.isCurrent ? (
          <p className="bilan-cover-current">
            {t("report:cover.in_progress", { date: f.longDate(period.endDate) })}
          </p>
        ) : null}
        <p>{t("report:cover.edited_on", { date: f.longDate(period.asOf) })}</p>
        <p>{t("report:cover.currency", { currency })}</p>
      </div>
      {keyFigures.length > 0 ? (
        <>
          <h2 className="bilan-cover-heading">{t("report:cover.key_figures")}</h2>
          <div className="bilan-kpis bilan-kpis-cover">
            {keyFigures.map((figure) => (
              <Kpi key={figure.key} label={figure.label} value={figure.value} sub={figure.sub} />
            ))}
          </div>
        </>
      ) : null}
      {included.length > 0 ? (
        <>
          <h2 className="bilan-cover-heading">{t("report:cover.contents")}</h2>
          <ol className="bilan-contents">
            {included.map((id) => (
              <li key={id}>{t(`report:sections.${id}`)}</li>
            ))}
          </ol>
        </>
      ) : (
        <p className="bilan-note">{t("report:cover.empty")}</p>
      )}
    </section>
  );
}

function Notes({ data, included }: { data: AnnualReportData; included: ReportSectionId[] }) {
  const { t } = useTranslation();
  const has = (id: ReportSectionId) => included.includes(id);
  const notes = [
    "general",
    has("netWorth") ? "net_worth" : null,
    has("performance") ? "performance" : null,
    data.netWorth.data?.velocity && data.performance.data?.total.gain != null ? "gain_gap" : null,
    has("spending") ? "spending" : null,
    has("treasury") ? "treasury" : null,
    data.income.data?.forecast ? "forecast" : null,
    has("envelopes") ? "envelopes" : null,
    has("exposure") ? "exposure" : null,
    has("envelopes") || has("exposure") || has("goals") || has("debt") ? "snapshot" : null,
  ].filter((note): note is string => note !== null);
  return (
    <section className="bilan-notes" aria-labelledby="bilan-notes-title">
      <h2 id="bilan-notes-title">{t("report:notes.title")}</h2>
      <ul>
        {notes.map((note) => (
          <li key={note}>{t(`report:notes.${note}`)}</li>
        ))}
      </ul>
    </section>
  );
}
