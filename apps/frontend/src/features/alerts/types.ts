/** The Health Center's alerts, as `crates/spending/src/alerts` computes them. */

export type AlertSeverity = "ERROR" | "WARNING" | "INFO";

export type AlertKind =
  | "low_balance"
  | "unusual_spending"
  | "large_debit"
  | "goal_compromised"
  | "envelope_nearly_full"
  | "concentration"
  | "stale_account";

/** What `figure` and `reference` count: an amount in `currency`, a percentage (0–100), days. */
export type AlertUnit = "amount" | "percent" | "days";

export interface Alert {
  /** Stable while the alert is about the same thing. */
  id: string;
  kind: AlertKind;
  severity: AlertSeverity;
  /** The wording within the kind, e.g. `below_zero`, `possibly_below`, `full`. */
  code: string;
  /** What the alert is about, as the user named it. */
  subject: string;
  subjectId?: string;
  figure: number;
  unit: AlertUnit;
  reference?: number;
  currency?: string;
  /** "YYYY-MM-DD" */
  date?: string;
  /** "YYYY-MM" */
  month?: string;
  /** A short label from the data, shown as is. */
  detail?: string;
  /** The app route that shows the figure. */
  link: string;
  /** Plain English, for the agents. */
  message: string;
  watchValue: number;
}

export interface AlertCounts {
  error: number;
  warning: number;
  info: number;
}

export interface AlertsReport {
  computedAt: string;
  baseCurrency: string;
  /** Not dismissed, most severe first. */
  alerts: Alert[];
  /** Dismissed, their figure unchanged since. */
  dismissed: Alert[];
  counts: AlertCounts;
  /** Checks whose data failed to load this time. */
  unavailable: AlertKind[];
  /** Nothing computed yet: the server computes in the background (the badge's read). */
  pending: boolean;
}

export interface AlertSettings {
  lowBalance: { enabled: boolean; horizonDays: number; threshold: number | null };
  unusualSpending: {
    enabled: boolean;
    ratio: number;
    minHistoryMonths: number;
    minExcess: number;
  };
  largeDebit: { enabled: boolean; multiple: number; windowDays: number };
  goals: { enabled: boolean };
  envelopes: { enabled: boolean; percent: number };
  concentration: { enabled: boolean; percent: number };
  staleAccounts: { enabled: boolean; days: number };
}

/** The server's defaults, for the settings sheet's reset. */
export const DEFAULT_ALERT_SETTINGS: AlertSettings = {
  lowBalance: { enabled: true, horizonDays: 60, threshold: null },
  unusualSpending: { enabled: true, ratio: 1.5, minHistoryMonths: 6, minExcess: 50 },
  largeDebit: { enabled: true, multiple: 3, windowDays: 7 },
  goals: { enabled: true },
  envelopes: { enabled: true, percent: 90 },
  concentration: { enabled: true, percent: 20 },
  staleAccounts: { enabled: true, days: 45 },
};

export const ALERT_SEVERITIES: AlertSeverity[] = ["ERROR", "WARNING", "INFO"];
