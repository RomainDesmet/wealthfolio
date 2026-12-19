// Les sections du bilan, mises en page pour l'écran et pour la feuille A4.
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { envelopeTypeLabel } from "@/features/envelopes/envelope-labels";
import { debtGauge } from "@/features/financial-profile/lib/debt-ratio";

import { LegendSwatch, MonthlyBars, NetWorthCurve, ShareBar } from "./report-charts";
import { useReportFormat } from "./report-format";
import type {
  DebtSection,
  EnvelopesSection,
  ExposureRow,
  ExposureSection,
  GoalRow,
  GoalsSection,
  IncomeSection,
  NetWorthSection,
  PerformanceSection,
  SpendingSection,
  TreasurySection,
} from "./report-sections";
import { monthsOfYear, type ReportPeriod } from "./report-year";

/* ------------------------------------------------------------------ Briques */

export function ReportSection(props: {
  id: string;
  title: string;
  /** Section sans historique : elle décrit le jour de l'édition. */
  snapshotOn?: string;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  const format = useReportFormat();
  return (
    <section
      className="bilan-section"
      aria-labelledby={`bilan-${props.id}`}
      data-section={props.id}
    >
      <div className="bilan-section-head">
        <h2 id={`bilan-${props.id}`}>{props.title}</h2>
        {props.snapshotOn ? (
          <span className="bilan-badge">
            {t("report:snapshot", { date: format.date(props.snapshotOn) })}
          </span>
        ) : null}
      </div>
      {props.children}
    </section>
  );
}

export function Kpi(props: { label: string; value: string; sub?: ReactNode; testId?: string }) {
  return (
    <div className="bilan-kpi">
      <div className="bilan-kpi-label">{props.label}</div>
      <div className="bilan-kpi-value" data-testid={props.testId}>
        {props.value}
      </div>
      {props.sub ? <div className="bilan-kpi-sub">{props.sub}</div> : null}
    </div>
  );
}

function SubTitle({ children }: { children: ReactNode }) {
  return <h3 className="bilan-subtitle">{children}</h3>;
}

/* ------------------------------------------------------------------ Patrimoine net */

export function NetWorthView({ data, period }: { data: NetWorthSection; period: ReportPeriod }) {
  const { t } = useTranslation();
  const f = useReportFormat();
  const c = data.currency;
  const velocity = data.velocity;
  const origins = velocity
    ? [
        { key: "contributions", value: velocity.contributions },
        { key: "market", value: velocity.portfolioGains },
        { key: "other_assets", value: velocity.otherAssetChanges },
        { key: "debt_repaid", value: velocity.equityBuilt },
      ].filter((row) => Math.round(row.value) !== 0)
    : [];
  return (
    <ReportSection id="net-worth" title={t("report:sections.netWorth")}>
      <div className="bilan-kpis">
        <Kpi
          label={t("report:net_worth.at", { date: f.date(data.start.date) })}
          value={f.money(data.start.value, c)}
        />
        <Kpi
          label={t("report:net_worth.at", { date: f.date(data.end.date) })}
          value={f.money(data.end.value, c)}
          testId="bilan-net-worth-end"
        />
        <Kpi
          label={t("report:net_worth.change")}
          value={f.money(data.change.amount, c, { signed: true })}
          sub={data.showPercent ? f.percent(data.change.percent, { signed: true }) : undefined}
        />
        <Kpi
          label={t("report:net_worth.assets_liabilities")}
          value={f.money(data.assets, c)}
          sub={t("report:net_worth.liabilities_sub", { amount: f.money(data.liabilities, c) })}
        />
      </div>

      {data.incompleteDays > 0 ? (
        <p className="bilan-warning" role="note" data-testid="bilan-net-worth-incomplete">
          {t("report:net_worth.incomplete", { count: data.incompleteDays })}
          {data.missingFx.length > 0
            ? ` ${t("report:net_worth.missing_fx", { pairs: data.missingFx.join(", ") })}`
            : null}
        </p>
      ) : null}

      <SubTitle>{t("report:net_worth.curve")}</SubTitle>
      <NetWorthCurve
        points={data.curve}
        startDate={data.start.date < period.startDate ? data.start.date : period.startDate}
        yearEnd={period.yearEnd}
        months={monthsOfYear(period.year)}
        hidden={f.hidden}
        axisLabel={(value) => f.compact(value, c)}
        pointLabel={(point) => `${f.date(point.date)} : ${f.money(point.value, c)}`}
        monthLabel={f.shortMonth}
        title={t("report:net_worth.curve")}
      />

      <div className="bilan-columns">
        {data.categories.length > 0 ? (
          <div>
            <SubTitle>{t("report:net_worth.by_category")}</SubTitle>
            <table className="bilan-table">
              <thead>
                <tr>
                  <th scope="col">{t("report:net_worth.col_category")}</th>
                  <th scope="col" className="num">
                    {f.date(data.start.date)}
                  </th>
                  <th scope="col" className="num">
                    {f.date(data.end.date)}
                  </th>
                  <th scope="col" className="num">
                    {t("report:net_worth.col_change")}
                  </th>
                </tr>
              </thead>
              <tbody>
                {data.categories.map((row) => (
                  <tr key={row.key}>
                    <th scope="row">{row.label}</th>
                    <td className="num">{f.money(row.start, c)}</td>
                    <td className="num">{f.money(row.end, c)}</td>
                    <td className="num">{f.money(row.change.amount, c, { signed: true })}</td>
                  </tr>
                ))}
                {data.liabilities > 0 || data.liabilitiesStart > 0 ? (
                  <tr>
                    <th scope="row">{t("report:net_worth.liabilities")}</th>
                    <td className="num">{f.money(-data.liabilitiesStart, c)}</td>
                    <td className="num">{f.money(-data.liabilities, c)}</td>
                    <td className="num">
                      {f.money(data.liabilitiesChange.amount, c, { signed: true })}
                    </td>
                  </tr>
                ) : null}
              </tbody>
              <tfoot>
                <tr>
                  <th scope="row">{t("report:net_worth.total")}</th>
                  <td className="num">{f.money(data.start.value, c)}</td>
                  <td className="num">{f.money(data.end.value, c)}</td>
                  <td className="num">{f.money(data.change.amount, c, { signed: true })}</td>
                </tr>
              </tfoot>
            </table>
          </div>
        ) : null}
        {origins.length > 0 ? (
          <div>
            <SubTitle>{t("report:net_worth.origin")}</SubTitle>
            <table className="bilan-table">
              <tbody>
                {origins.map((row) => (
                  <tr key={row.key}>
                    <th scope="row">{t(`report:net_worth.origins.${row.key}`)}</th>
                    <td className="num">{f.money(row.value, c, { signed: true })}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        ) : null}
      </div>
    </ReportSection>
  );
}

/* ------------------------------------------------------------------ Performance */

export function PerformanceView({ data }: { data: PerformanceSection }) {
  const { t } = useTranslation();
  const f = useReportFormat();
  const c = data.currency;
  return (
    <ReportSection id="performance" title={t("report:sections.performance")}>
      <div className="bilan-kpis">
        <Kpi
          label={
            data.total.twrIsRoi
              ? t("performance:return_view.return_on_cost")
              : t("report:performance.twr")
          }
          value={f.percent(data.total.twr, { signed: true })}
          sub={
            data.total.twrIsRoi
              ? t("report:performance.roi_note")
              : t("report:performance.twr_hint")
          }
          testId="bilan-twr"
        />
        <Kpi
          label={t("report:performance.mwr")}
          value={f.percent(data.total.mwr, { signed: true })}
          sub={t("report:performance.mwr_hint")}
        />
        <Kpi
          label={t("report:performance.gain")}
          value={f.money(data.total.gain, c, { signed: true })}
        />
        <Kpi
          label={t("report:performance.risk")}
          value={f.percent(data.total.volatility)}
          sub={
            data.total.maxDrawdown != null
              ? t("report:performance.drawdown", {
                  value: f.percent(-Math.abs(data.total.maxDrawdown)),
                })
              : undefined
          }
        />
      </div>
      {data.accounts.length > 0 ? (
        <>
          <SubTitle>{t("report:performance.by_account")}</SubTitle>
          <table className="bilan-table">
            <thead>
              <tr>
                <th scope="col">{t("report:performance.col_account")}</th>
                <th scope="col" className="num">
                  {t("report:performance.col_twr")}
                </th>
                <th scope="col" className="num">
                  {t("report:performance.col_mwr")}
                </th>
                <th scope="col" className="num">
                  {t("report:performance.col_gain")}
                </th>
              </tr>
            </thead>
            <tbody>
              {data.accounts.map((row) => (
                <tr key={row.id}>
                  <th scope="row">{row.name}</th>
                  <td className="num" data-testid={`bilan-twr-${row.id}`}>
                    {f.percent(row.twr, { signed: true })}
                    {row.twrIsRoi ? (
                      <span className="bilan-kpi-sub">
                        {" "}
                        {t("performance:return_view.return_on_cost_short")}*
                      </span>
                    ) : null}
                  </td>
                  <td className="num">{f.percent(row.mwr, { signed: true })}</td>
                  <td className="num">{f.money(row.gain, c, { signed: true })}</td>
                </tr>
              ))}
            </tbody>
          </table>
          {data.accounts.some((row) => row.twrIsRoi) ? (
            <p className="bilan-note" data-testid="bilan-twr-roi-note">
              * {t("performance:return_view.return_on_cost")} — {t("report:performance.roi_note")}
            </p>
          ) : null}
        </>
      ) : null}
    </ReportSection>
  );
}

/* ------------------------------------------------------------------ Dépenses */

export function SpendingView({ data, period }: { data: SpendingSection; period: ReportPeriod }) {
  const { t } = useTranslation();
  const f = useReportFormat();
  const c = data.currency;
  const series = [
    {
      key: "spent",
      label: t("report:spending.spent"),
      style: "solid" as const,
      values: data.months.map((m) => m.spent),
    },
    {
      key: "income",
      label: t("report:spending.income"),
      style: "hatched" as const,
      values: data.months.map((m) => m.income),
    },
  ];
  return (
    <ReportSection id="spending" title={t("report:sections.spending")}>
      <div className="bilan-kpis">
        <Kpi
          label={t("report:spending.spent")}
          value={f.money(data.spent, c)}
          testId="bilan-spent"
        />
        <Kpi label={t("report:spending.income")} value={f.money(data.income, c)} />
        <Kpi
          label={t("report:spending.savings_rate")}
          value={f.percent(data.savingsRate)}
          sub={t("report:spending.savings_rate_hint")}
        />
        {Math.round(data.saved) !== 0 ? (
          <Kpi label={t("report:spending.saved")} value={f.money(data.saved, c)} />
        ) : null}
      </div>
      <div className="bilan-columns">
        <div>
          <SubTitle>{t("report:spending.top_categories")}</SubTitle>
          <table className="bilan-table bilan-table-bars">
            <tbody>
              {data.categories.map((row) => (
                <tr key={row.id}>
                  <th scope="row">{row.name}</th>
                  <td className="bar">
                    <ShareBar share={row.share} label={f.percent(row.share)} />
                  </td>
                  <td className="num">{f.percent(row.share, { digits: 0 })}</td>
                  <td className="num">{f.money(row.amount, c)}</td>
                </tr>
              ))}
              {data.other > 0 ? (
                <tr>
                  <th scope="row">{t("report:spending.other")}</th>
                  <td className="bar" />
                  <td className="num" />
                  <td className="num">{f.money(data.other, c)}</td>
                </tr>
              ) : null}
            </tbody>
          </table>
        </div>
      </div>
      <SubTitle>{t("report:spending.monthly")}</SubTitle>
      <Legend items={series} />
      <MonthlyBars
        months={monthsOfYear(period.year)}
        series={series}
        hidden={f.hidden}
        axisLabel={(value) => f.compact(value, c)}
        barLabel={(s, month, value) => `${s.label}, ${f.longMonth(month)} : ${f.money(value, c)}`}
        monthLabel={f.shortMonth}
        title={t("report:spending.monthly")}
      />
    </ReportSection>
  );
}

function Legend({
  items,
}: {
  items: { key: string; label: string; style: "solid" | "hatched" }[];
}) {
  return (
    <div className="bilan-legend">
      {items.map((item) => (
        <span key={item.key}>
          <LegendSwatch style={item.style} />
          {item.label}
        </span>
      ))}
    </div>
  );
}

/* ------------------------------------------------------------------ Trésorerie */

export function TreasuryView({ data }: { data: TreasurySection }) {
  const { t } = useTranslation();
  const f = useReportFormat();
  const c = data.currency;
  return (
    <ReportSection id="treasury" title={t("report:sections.treasury")}>
      <div className="bilan-kpis">
        <Kpi
          label={t("report:treasury.reserve", { date: f.date(data.measuredOn) })}
          value={
            data.monthsCovered != null
              ? t("report:treasury.reserve_value", { months: f.decimal(data.monthsCovered) })
              : "—"
          }
          sub={data.monthsCovered == null ? t("report:treasury.no_average") : undefined}
          testId="bilan-reserve"
        />
        <Kpi
          label={t("report:treasury.cash", { date: f.date(data.measuredOn) })}
          value={f.money(data.cash, c)}
        />
        <Kpi
          label={t("report:treasury.average")}
          value={f.money(data.averageMonthlySpending, c)}
          sub={
            data.averageFrom && data.averageTo
              ? t("report:treasury.average_span", {
                  from: f.longMonth(data.averageFrom),
                  to: f.longMonth(data.averageTo),
                })
              : undefined
          }
        />
        <Kpi
          label={t("report:treasury.balance_change")}
          value={f.money(data.closingBalance - data.openingBalance, c, { signed: true })}
          sub={t("report:treasury.balance_span", {
            from: f.money(data.openingBalance, c),
            to: f.money(data.closingBalance, c),
          })}
        />
      </div>
    </ReportSection>
  );
}

/* ------------------------------------------------------------------ Revenus passifs */

export function IncomeView({ data, period }: { data: IncomeSection; period: ReportPeriod }) {
  const { t } = useTranslation();
  const f = useReportFormat();
  const c = data.currency;
  const hasMonths = data.months.some((m) => m.amount > 0);
  return (
    <ReportSection id="income" title={t("report:sections.income")}>
      <div className="bilan-kpis">
        <Kpi
          label={t("report:income.received", { year: period.year })}
          value={f.money(data.received, c)}
          testId="bilan-income-received"
        />
        {data.dividends != null ? (
          <Kpi label={t("report:income.dividends")} value={f.money(data.dividends, c)} />
        ) : null}
        {data.interest != null ? (
          <Kpi label={t("report:income.interest")} value={f.money(data.interest, c)} />
        ) : null}
        {data.forecast ? (
          <Kpi
            label={t("report:income.forecast")}
            value={f.money(data.forecast.total, data.forecast.currency)}
            sub={t("report:income.forecast_sub", {
              confirmed: f.money(data.forecast.confirmed, data.forecast.currency),
              from: f.date(data.forecast.startDate),
              to: f.date(data.forecast.endDate),
            })}
          />
        ) : null}
      </div>
      {hasMonths ? (
        <>
          <SubTitle>{t("report:income.monthly")}</SubTitle>
          <MonthlyBars
            months={data.months.map((m) => m.month)}
            series={[
              {
                key: "income",
                label: t("report:income.received_short"),
                style: "solid",
                values: data.months.map((m) => m.amount),
              },
            ]}
            hidden={f.hidden}
            height={150}
            axisLabel={(value) => f.compact(value, c)}
            barLabel={(_, month, value) => `${f.longMonth(month)} : ${f.money(value, c)}`}
            monthLabel={f.shortMonth}
            title={t("report:income.monthly")}
          />
        </>
      ) : null}
      {data.unconvertedCurrencies.length > 0 ? (
        <p className="bilan-note" data-testid="bilan-income-unconverted">
          {t(
            data.unconvertedScope === "year"
              ? "report:income.unconverted"
              : "report:income.unconverted_history",
            { currencies: data.unconvertedCurrencies.join(", ") },
          )}
        </p>
      ) : null}
    </ReportSection>
  );
}

/* ------------------------------------------------------------------ Enveloppes */

export function EnvelopesView({ data, period }: { data: EnvelopesSection; period: ReportPeriod }) {
  const { t } = useTranslation();
  const f = useReportFormat();
  const c = data.currency;
  const anyNotComputed = data.rows.some((row) => row.taxNotComputed);
  return (
    <ReportSection id="envelopes" title={t("report:sections.envelopes")} snapshotOn={data.asOf}>
      <table className="bilan-table">
        <thead>
          <tr>
            <th scope="col">{t("report:envelopes.col_envelope")}</th>
            <th scope="col" className="num">
              {t("report:envelopes.col_value")}
            </th>
            <th scope="col" className="num">
              {t("report:envelopes.col_tax")}
            </th>
            <th scope="col" className="num">
              {t("report:envelopes.col_fees")}
            </th>
          </tr>
        </thead>
        <tbody>
          {data.rows.map((row) => (
            <tr key={row.key}>
              <th scope="row">
                {envelopeTypeLabel(t, row.key)}
                {row.accountCount > 1 ? (
                  <span className="bilan-muted">
                    {" "}
                    · {t("report:envelopes.accounts", { count: row.accountCount })}
                  </span>
                ) : null}
              </th>
              <td className="num">{f.money(row.value, c)}</td>
              <td className="num">
                {f.money(row.latentTax, c)}
                {row.taxNotComputed ? <sup>*</sup> : null}
              </td>
              <td className="num">{f.money(row.yearlyFees, c)}</td>
            </tr>
          ))}
        </tbody>
        <tfoot>
          <tr>
            <th scope="row">{t("report:envelopes.total")}</th>
            <td className="num">{f.money(data.totals.value, c)}</td>
            <td className="num">{f.money(data.totals.latentTax, c)}</td>
            <td className="num">{f.money(data.totals.yearlyFees, c)}</td>
          </tr>
        </tfoot>
      </table>
      {anyNotComputed ? <p className="bilan-note">* {t("report:envelopes.tax_at_exit")}</p> : null}
      {data.milestones.length > 0 ? (
        <>
          <SubTitle>{t("report:envelopes.milestones")}</SubTitle>
          <ul className="bilan-milestones">
            {data.milestones.map((m) => (
              <li key={m.accountId} data-state={m.state}>
                <span className="bilan-milestone-state">
                  {t(`report:envelopes.milestone_state.${m.state}`, { year: period.year })}
                </span>
                <span>
                  {t("report:envelopes.milestone", {
                    account: m.accountName,
                    envelope: envelopeTypeLabel(t, m.envelopeType),
                    years: m.years,
                    date: f.date(m.date),
                  })}
                </span>
              </li>
            ))}
          </ul>
        </>
      ) : null}
    </ReportSection>
  );
}

/* ------------------------------------------------------------------ Exposition */

function ExposureTable({ title, rows }: { title: string; rows: ExposureRow[] }) {
  const f = useReportFormat();
  if (rows.length === 0) return null;
  return (
    <div>
      <SubTitle>{title}</SubTitle>
      <table className="bilan-table bilan-table-bars">
        <tbody>
          {rows.map((row) => (
            <tr key={row.id}>
              <th scope="row">{row.name}</th>
              <td className="bar">
                <ShareBar share={row.percentage / 100} />
              </td>
              <td className="num">{f.percent(row.percentage / 100)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export function ExposureView({ data, asOf }: { data: ExposureSection; asOf: string }) {
  const { t } = useTranslation();
  const f = useReportFormat();
  const concentration = (kind: "countries" | "sectors") => {
    const value = kind === "countries" ? data.countryConcentration : data.sectorConcentration;
    if (!value) return null;
    return (
      <Kpi
        label={t(`report:exposure.effective_${kind}`)}
        value={`≈ ${f.decimal(value.effective)}`}
        sub={
          <>
            {value.largest
              ? t("report:exposure.largest", {
                  name: value.largest.name,
                  share: f.percent(value.largest.share),
                })
              : null}
            <span className="bilan-kpi-sub-line">
              {t("report:exposure.covered", {
                share: f.percent(Math.min(value.coveredShare, 1)),
              })}
            </span>
          </>
        }
      />
    );
  };
  return (
    <ReportSection id="exposure" title={t("report:sections.exposure")} snapshotOn={asOf}>
      <div className="bilan-kpis">
        <Kpi
          label={t("report:exposure.invested")}
          value={f.money(data.totalValue, data.currency)}
        />
        {concentration("countries")}
        {concentration("sectors")}
      </div>
      <div className="bilan-columns">
        <ExposureTable title={t("report:exposure.top_countries")} rows={data.countries} />
        <ExposureTable title={t("report:exposure.top_sectors")} rows={data.sectors} />
      </div>
    </ReportSection>
  );
}

/* ------------------------------------------------------------------ Objectifs */

const sameText = (a: string, b: string) =>
  a.trim().localeCompare(b.trim(), undefined, { sensitivity: "base" }) === 0;

function goalStatus(goal: GoalRow): string {
  if (goal.lifecycle === "achieved" || (goal.progress ?? 0) >= 1) return "achieved";
  return goal.health;
}

export function GoalsView({ data, asOf }: { data: GoalsSection; asOf: string }) {
  const { t } = useTranslation();
  const f = useReportFormat();
  return (
    <ReportSection id="goals" title={t("report:sections.goals")} snapshotOn={asOf}>
      <table className="bilan-table bilan-table-goals">
        <thead>
          <tr>
            <th scope="col">{t("report:goals.col_goal")}</th>
            <th scope="col">{t("report:goals.col_status")}</th>
            <th scope="col">{t("report:goals.col_progress")}</th>
            <th scope="col" className="num">
              {t("report:goals.col_amount")}
            </th>
            <th scope="col" className="num">
              {t("report:goals.col_deadline")}
            </th>
          </tr>
        </thead>
        <tbody>
          {data.goals.map((goal) => {
            const status = goalStatus(goal);
            return (
              <tr key={goal.id}>
                <th scope="row">
                  {goal.title}
                  {sameText(goal.title, t(`goals:type.${goal.goalType}`)) ? null : (
                    <span className="bilan-muted"> · {t(`goals:type.${goal.goalType}`)}</span>
                  )}
                </th>
                <td>
                  <span className="bilan-status" data-status={status}>
                    <span className="bilan-status-mark" aria-hidden>
                      {STATUS_MARKS[status] ?? "·"}
                    </span>
                    {t(`report:goals.status.${status}`)}
                  </span>
                </td>
                <td className="bilan-progress">
                  {goal.progress != null ? (
                    <>
                      <ShareBar share={goal.progress} />
                      <span className="num">{f.percent(goal.progress, { digits: 0 })}</span>
                    </>
                  ) : (
                    "—"
                  )}
                </td>
                <td className="num">
                  {f.money(goal.current, goal.currency)}
                  {goal.target != null ? (
                    <span className="bilan-muted"> / {f.money(goal.target, goal.currency)}</span>
                  ) : null}
                </td>
                <td className="num">
                  {goal.deadline ? f.date(goal.deadline) : t("report:goals.no_deadline")}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </ReportSection>
  );
}

/** Le statut se lit aussi sans couleur. */
const STATUS_MARKS: Record<string, string> = {
  achieved: "✓",
  on_track: "●",
  at_risk: "▲",
  off_track: "✕",
  not_applicable: "○",
};

/* ------------------------------------------------------------------ Endettement */

export function DebtView({ data, asOf }: { data: DebtSection; asOf: string }) {
  const { t } = useTranslation();
  const f = useReportFormat();
  const c = data.currency;
  const gauge = data.ratio != null ? debtGauge(data.ratio, data.reference) : null;
  return (
    <ReportSection id="debt" title={t("report:sections.debt")} snapshotOn={asOf}>
      <div className="bilan-kpis">
        <Kpi
          label={t("report:debt.ratio")}
          value={data.state === "paidOff" ? f.percent(0) : f.percent(data.ratio)}
          sub={
            gauge && data.ratio != null ? (
              <span className="bilan-gauge">
                <ShareBar share={gauge.fill / 100} mark={gauge.mark / 100} />
                <span>
                  {t("report:debt.reference", { value: f.percent(data.reference, { digits: 0 }) })}
                </span>
              </span>
            ) : data.state !== "ratio" ? (
              t(`report:debt.state.${data.state}`)
            ) : undefined
          }
          testId="bilan-debt-ratio"
        />
        <Kpi label={t("report:debt.monthly_payments")} value={f.money(data.monthlyPayments, c)} />
        <Kpi label={t("report:debt.remaining")} value={f.money(data.remainingCapital, c)} />
      </div>
      {data.loans.length > 0 ? (
        <table className="bilan-table">
          <thead>
            <tr>
              <th scope="col">{t("report:debt.col_loan")}</th>
              <th scope="col" className="num">
                {t("report:debt.col_remaining")}
              </th>
              <th scope="col" className="num">
                {t("report:debt.col_rate")}
              </th>
              <th scope="col" className="num">
                {t("report:debt.col_end")}
              </th>
            </tr>
          </thead>
          <tbody>
            {data.loans.map((loan) => (
              <tr key={loan.id}>
                <th scope="row">{loan.name}</th>
                <td className="num">{f.money(loan.remainingCapital, loan.currency)}</td>
                <td className="num">
                  {loan.annualRate != null ? f.percent(loan.annualRate / 100, { digits: 2 }) : "—"}
                </td>
                <td className="num">{loan.endDate ? f.date(loan.endDate) : "—"}</td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : null}
    </ReportSection>
  );
}
