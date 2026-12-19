// Graphiques du bilan, en SVG : nets à l'impression, imprimés même sans « graphiques
// d'arrière-plan », lisibles en noir et blanc (une série pleine, l'autre hachurée, et des
// libellés). Au survol, l'infobulle native du point ou de la barre donne sa valeur.
import { useId } from "react";

import { boxPath, niceTicks } from "./report-chart-scale";
import { HIDDEN_AMOUNT } from "./report-format";

const WIDTH = 680;
const PAD_LEFT = 56;
const PAD_RIGHT = 12;
const PAD_TOP = 10;
const PAD_BOTTOM = 24;

function dayIndex(iso: string): number {
  return (
    Date.UTC(Number(iso.slice(0, 4)), Number(iso.slice(5, 7)) - 1, Number(iso.slice(8, 10))) /
    86_400_000
  );
}

export interface CurvePoint {
  date: string;
  value: number;
}

/** La courbe du patrimoine net sur l'année : un point au 1er janvier puis à chaque fin de mois. */
export function NetWorthCurve(props: {
  points: CurvePoint[];
  startDate: string;
  yearEnd: string;
  months: string[];
  hidden: boolean;
  axisLabel: (value: number) => string;
  pointLabel: (point: CurvePoint) => string;
  monthLabel: (month: string) => string;
  title: string;
}) {
  const height = 210;
  const plotW = WIDTH - PAD_LEFT - PAD_RIGHT;
  const plotH = height - PAD_TOP - PAD_BOTTOM;
  const values = props.points.map((p) => p.value);
  const ticks = niceTicks(Math.min(...values), Math.max(...values));
  const lo = ticks[0];
  const hi = ticks[ticks.length - 1];
  const start = dayIndex(props.startDate);
  const span = Math.max(1, dayIndex(props.yearEnd) - start + 1);
  const x = (iso: string) => PAD_LEFT + ((dayIndex(iso) - start) / span) * plotW;
  const y = (value: number) => PAD_TOP + plotH - ((value - lo) / (hi - lo || 1)) * plotH;
  const line = props.points
    .map((p, i) => `${i ? "L" : "M"}${x(p.date).toFixed(1)},${y(p.value).toFixed(1)}`)
    .join("");
  const last = props.points[props.points.length - 1];
  const area = `${line}L${x(last.date).toFixed(1)},${y(lo).toFixed(1)}L${x(props.points[0].date).toFixed(1)},${y(lo).toFixed(1)}Z`;

  return (
    <div className="bilan-chart-frame">
      <svg
        className="bilan-chart"
        viewBox={`0 0 ${WIDTH} ${height}`}
        role="img"
        aria-label={props.title}
        data-testid="bilan-net-worth-curve"
      >
        {ticks.map((tick) => (
          <g key={tick}>
            <line
              className="bilan-grid"
              x1={PAD_LEFT}
              x2={WIDTH - PAD_RIGHT}
              y1={y(tick)}
              y2={y(tick)}
            />
            <text className="bilan-axis" x={PAD_LEFT - 6} y={y(tick)} dy="0.32em" textAnchor="end">
              {props.hidden ? HIDDEN_AMOUNT : props.axisLabel(tick)}
            </text>
          </g>
        ))}
        {props.months.map((month) => {
          const mid = x(`${month}-15`);
          return (
            <text key={month} className="bilan-axis" x={mid} y={height - 6} textAnchor="middle">
              {props.monthLabel(month)}
            </text>
          );
        })}
        <path className="bilan-area" d={area} />
        <path className="bilan-line" d={line} />
        {props.points.map((point) => (
          <circle
            key={point.date}
            className="bilan-point"
            cx={x(point.date)}
            cy={y(point.value)}
            r={3}
          >
            <title>{props.pointLabel(point)}</title>
          </circle>
        ))}
      </svg>
    </div>
  );
}

export interface BarSeries {
  key: string;
  label: string;
  /** Pleine ou hachurée : la différence se lit aussi en noir et blanc. */
  style: "solid" | "hatched";
  values: number[];
}

/** Barres mensuelles, une ou deux séries côte à côte. */
export function MonthlyBars(props: {
  months: string[];
  series: BarSeries[];
  hidden: boolean;
  axisLabel: (value: number) => string;
  barLabel: (series: BarSeries, month: string, value: number) => string;
  monthLabel: (month: string) => string;
  title: string;
  height?: number;
}) {
  const id = useId().replace(/[^\w-]/g, "");
  const height = props.height ?? 190;
  const plotW = WIDTH - PAD_LEFT - PAD_RIGHT;
  const plotH = height - PAD_TOP - PAD_BOTTOM;
  const max = Math.max(0, ...props.series.flatMap((s) => s.values));
  const ticks = niceTicks(0, max || 1).filter((tick) => tick >= 0);
  const hi = ticks[ticks.length - 1] || 1;
  const slot = plotW / props.months.length;
  const gap = 2;
  const barW = Math.max(3, (slot * 0.72 - gap * (props.series.length - 1)) / props.series.length);
  const y = (value: number) => PAD_TOP + plotH - (Math.max(0, value) / hi) * plotH;

  return (
    <div className="bilan-chart-frame">
      <svg
        className="bilan-chart"
        viewBox={`0 0 ${WIDTH} ${height}`}
        role="img"
        aria-label={props.title}
      >
        <defs>
          <pattern
            id={`${id}-hatch`}
            width="5"
            height="5"
            patternUnits="userSpaceOnUse"
            patternTransform="rotate(45)"
          >
            <path className="bilan-hatch-bg" d="M0,0H5V5H0Z" />
            <line className="bilan-hatch-line" x1="0" y1="0" x2="0" y2="5" />
          </pattern>
        </defs>
        {ticks.map((tick) => (
          <g key={tick}>
            <line
              className="bilan-grid"
              x1={PAD_LEFT}
              x2={WIDTH - PAD_RIGHT}
              y1={y(tick)}
              y2={y(tick)}
            />
            <text className="bilan-axis" x={PAD_LEFT - 6} y={y(tick)} dy="0.32em" textAnchor="end">
              {props.hidden ? HIDDEN_AMOUNT : props.axisLabel(tick)}
            </text>
          </g>
        ))}
        {props.months.map((month, monthIndex) => {
          const groupW = barW * props.series.length + gap * (props.series.length - 1);
          const left = PAD_LEFT + slot * monthIndex + (slot - groupW) / 2;
          return (
            <g key={month}>
              {props.series.map((series, seriesIndex) => {
                const value = series.values[monthIndex] ?? 0;
                const top = y(value);
                const h = Math.max(0, PAD_TOP + plotH - top);
                return (
                  <path
                    key={series.key}
                    className={
                      series.style === "solid" ? "bilan-bar" : "bilan-bar bilan-bar-hatched"
                    }
                    d={boxPath(left + seriesIndex * (barW + gap), top, barW, h, 1.5, true)}
                    style={series.style === "hatched" ? { fill: `url(#${id}-hatch)` } : undefined}
                  >
                    <title>{props.barLabel(series, month, value)}</title>
                  </path>
                );
              })}
              <text
                className="bilan-axis"
                x={PAD_LEFT + slot * (monthIndex + 0.5)}
                y={height - 6}
                textAnchor="middle"
              >
                {props.monthLabel(month)}
              </text>
            </g>
          );
        })}
      </svg>
    </div>
  );
}

/** La légende d'une série de barres (même motif que la barre). */
export function LegendSwatch({ style }: { style: BarSeries["style"] }) {
  const id = useId().replace(/[^\w-]/g, "");
  return (
    <svg className="bilan-swatch" viewBox="0 0 12 12" aria-hidden>
      <defs>
        <pattern
          id={`${id}-hatch`}
          width="4"
          height="4"
          patternUnits="userSpaceOnUse"
          patternTransform="rotate(45)"
        >
          <path className="bilan-hatch-bg" d="M0,0H4V4H0Z" />
          <line className="bilan-hatch-line" x1="0" y1="0" x2="0" y2="4" />
        </pattern>
      </defs>
      <path
        className={style === "solid" ? "bilan-bar" : "bilan-bar bilan-bar-hatched"}
        d={boxPath(0, 0, 12, 12, 2)}
        style={style === "hatched" ? { fill: `url(#${id}-hatch)` } : undefined}
      />
    </svg>
  );
}

/** Une barre de part (0–1), avec un repère facultatif (le seuil de 35 % de l'endettement). */
export function ShareBar({ share, mark, label }: { share: number; mark?: number; label?: string }) {
  const width = Math.min(100, Math.max(0, share * 100));
  return (
    <svg
      className="bilan-sharebar"
      viewBox="0 0 100 8"
      preserveAspectRatio="none"
      role="presentation"
    >
      <path className="bilan-sharebar-track" d={boxPath(0, 0, 100, 8, 2)} />
      <path className="bilan-bar" d={boxPath(0, 0, width, 8, 2)}>
        {label ? <title>{label}</title> : null}
      </path>
      {mark != null ? (
        <line
          className="bilan-mark"
          x1={mark * 100}
          x2={mark * 100}
          y1="-1"
          y2="9"
          vectorEffect="non-scaling-stroke"
        />
      ) : null}
    </svg>
  );
}
