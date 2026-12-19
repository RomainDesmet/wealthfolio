use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// How much an alert deserves a look. Same words as the Health Center's severities, so the
/// badge and the page share their colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AlertSeverity {
    Info,
    Warning,
    Error,
}

impl AlertSeverity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Info => "INFO",
            Self::Warning => "WARNING",
            Self::Error => "ERROR",
        }
    }
}

/// What an alert is about; one check each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertKind {
    /// The Treasury forecast takes a balance under zero or under the threshold.
    LowBalance,
    /// A category's spending in the last complete month, against its usual month.
    UnusualSpending,
    /// A debit of the last days far above the account's usual large debits.
    LargeDebit,
    /// A savings goal whose status is Compromised.
    GoalCompromised,
    /// An envelope whose versements ceiling (PEA, PEA-PME, PEL…) is nearly used up.
    EnvelopeNearlyFull,
    /// One stock or crypto-asset held directly weighs more than the threshold in the
    /// invested portfolio; funds are left out.
    Concentration,
    /// An account that used to be updated every month and has not been for weeks.
    StaleAccount,
}

impl AlertKind {
    pub const ALL: [AlertKind; 7] = [
        AlertKind::LowBalance,
        AlertKind::UnusualSpending,
        AlertKind::LargeDebit,
        AlertKind::GoalCompromised,
        AlertKind::EnvelopeNearlyFull,
        AlertKind::Concentration,
        AlertKind::StaleAccount,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::LowBalance => "low_balance",
            Self::UnusualSpending => "unusual_spending",
            Self::LargeDebit => "large_debit",
            Self::GoalCompromised => "goal_compromised",
            Self::EnvelopeNearlyFull => "envelope_nearly_full",
            Self::Concentration => "concentration",
            Self::StaleAccount => "stale_account",
        }
    }

    /// The kind an alert id starts with (`kind:subject[:period]`).
    pub fn of_id(id: &str) -> Option<AlertKind> {
        let prefix = id.split(':').next()?;
        Self::ALL.into_iter().find(|kind| kind.as_str() == prefix)
    }
}

/// What `Alert::figure` and `Alert::reference` count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertUnit {
    /// An amount in `Alert::currency`.
    Amount,
    /// A percentage, 0–100.
    Percent,
    /// A number of days.
    Days,
}

/// One alert: a figure worth a look, why, and the screen that shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Alert {
    /// Stable while the alert is about the same thing: `kind:subject[:period]`.
    pub id: String,
    pub kind: AlertKind,
    pub severity: AlertSeverity,
    /// The wording within the kind, e.g. `below_zero`, `below_threshold`, `possibly_below`.
    pub code: String,
    /// What the alert is about, as the user named it: an account, a category, a goal…
    pub subject: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject_id: Option<String>,
    /// The figure behind the alert.
    pub figure: f64,
    pub unit: AlertUnit,
    /// What the figure is compared with (threshold, median, usual amount, limit), same unit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<f64>,
    /// The currency of the amounts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    /// "YYYY-MM-DD": the day the alert points at (projected crossing, debit, last update).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// "YYYY-MM": the month the alert is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub month: Option<String>,
    /// A short label from the data (the debit's description), shown as is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// The app route that shows the figure.
    pub link: String,
    /// Plain English, for the agents; the app words the alert from the fields above.
    pub message: String,
    /// The value a dismissal remembers: the alert comes back when it moves materially.
    pub watch_value: f64,
}

/// Alerts counted by severity.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlertCounts {
    pub error: usize,
    pub warning: usize,
    pub info: usize,
}

impl AlertCounts {
    pub fn of(alerts: &[Alert]) -> Self {
        let mut counts = Self::default();
        for alert in alerts {
            match alert.severity {
                AlertSeverity::Error => counts.error += 1,
                AlertSeverity::Warning => counts.warning += 1,
                AlertSeverity::Info => counts.info += 1,
            }
        }
        counts
    }
}

/// The alerts of the moment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlertsReport {
    /// When the figures were computed; they are kept a few minutes.
    pub computed_at: DateTime<Utc>,
    pub base_currency: String,
    /// The alerts not dismissed, most severe first.
    pub alerts: Vec<Alert>,
    /// The alerts dismissed whose figure has not moved materially since.
    pub dismissed: Vec<Alert>,
    /// Counts of `alerts`.
    pub counts: AlertCounts,
    /// Checks that could not run this time (their data failed to load); they run again
    /// on the next call.
    pub unavailable: Vec<AlertKind>,
    /// Nothing computed yet: a computation runs in the background (the badge's read).
    #[serde(default)]
    pub pending: bool,
}

/// A dismissed alert: what it said when the user saw it. It shows again when its figure
/// gets materially worse, its severity rises or its wording changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlertDismissal {
    pub watch_value: f64,
    pub severity: AlertSeverity,
    pub code: String,
    pub dismissed_at: DateTime<Utc>,
    /// The last computation that found the alert; a dismissal is forgotten only after
    /// a long absence.
    pub seen_at: DateTime<Utc>,
}

pub type AlertDismissals = BTreeMap<String, AlertDismissal>;

// ----------------------------------------------------------------------------------------
// Settings
// ----------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LowBalanceSettings {
    pub enabled: bool,
    /// How far ahead the forecast is read, in days (the forecast runs 90).
    pub horizon_days: u32,
    /// The everyday accounts' floor, in the base currency; `None` takes the Treasury tab's
    /// low-balance threshold, and zero without one.
    pub threshold: Option<f64>,
}

impl Default for LowBalanceSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            horizon_days: 60,
            threshold: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UnusualSpendingSettings {
    pub enabled: bool,
    /// The month counts as unusual above this multiple of the category's median month.
    pub ratio: f64,
    /// Months with spending, among the twelve before, a category needs to have a median.
    pub min_history_months: u32,
    /// The month must also exceed the median by this amount, in the base currency.
    pub min_excess: f64,
}

impl Default for UnusualSpendingSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            ratio: 1.5,
            min_history_months: 6,
            min_excess: 50.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LargeDebitSettings {
    pub enabled: bool,
    /// A debit counts as unusual above this multiple of the account's usual large debits.
    pub multiple: f64,
    /// The days looked at, today included.
    pub window_days: u32,
}

impl Default for LargeDebitSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            multiple: 3.0,
            window_days: 7,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ToggleSettings {
    pub enabled: bool,
}

impl Default for ToggleSettings {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EnvelopeSettings {
    pub enabled: bool,
    /// The share of the ceiling used from which the alert shows, 0–100.
    pub percent: f64,
}

impl Default for EnvelopeSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            percent: 90.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ConcentrationSettings {
    pub enabled: bool,
    /// The share of the invested portfolio above which a line shows, 0–100.
    pub percent: f64,
}

impl Default for ConcentrationSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            percent: 20.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StaleAccountSettings {
    pub enabled: bool,
    /// Days without a new activity or balance.
    pub days: u32,
}

impl Default for StaleAccountSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            days: 45,
        }
    }
}

/// The user's alert choices, kept in the app settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AlertSettings {
    pub low_balance: LowBalanceSettings,
    pub unusual_spending: UnusualSpendingSettings,
    pub large_debit: LargeDebitSettings,
    pub goals: ToggleSettings,
    pub envelopes: EnvelopeSettings,
    pub concentration: ConcentrationSettings,
    pub stale_accounts: StaleAccountSettings,
}

impl AlertSettings {
    /// The settings with every value brought into its range: a stored or sent value out of
    /// range never makes a check silent or noisy by accident.
    pub fn sanitized(mut self) -> Self {
        let defaults = Self::default();
        fn finite_in(value: f64, min: f64, max: f64, fallback: f64) -> f64 {
            if value.is_finite() {
                value.clamp(min, max)
            } else {
                fallback
            }
        }
        self.low_balance.horizon_days = self.low_balance.horizon_days.clamp(7, 90);
        self.low_balance.threshold = self
            .low_balance
            .threshold
            .filter(|value| value.is_finite())
            .map(|value| value.max(0.0));
        let unusual = &mut self.unusual_spending;
        unusual.ratio = finite_in(unusual.ratio, 1.1, 10.0, defaults.unusual_spending.ratio);
        unusual.min_history_months = unusual.min_history_months.clamp(3, 12);
        unusual.min_excess = finite_in(
            unusual.min_excess,
            0.0,
            1e9,
            defaults.unusual_spending.min_excess,
        );
        let debit = &mut self.large_debit;
        debit.multiple = finite_in(debit.multiple, 1.5, 20.0, defaults.large_debit.multiple);
        debit.window_days = debit.window_days.clamp(1, 31);
        self.envelopes.percent = finite_in(
            self.envelopes.percent,
            50.0,
            100.0,
            defaults.envelopes.percent,
        );
        self.concentration.percent = finite_in(
            self.concentration.percent,
            5.0,
            100.0,
            defaults.concentration.percent,
        );
        self.stale_accounts.days = self.stale_accounts.days.clamp(14, 365);
        self
    }

    pub fn is_enabled(&self, kind: AlertKind) -> bool {
        match kind {
            AlertKind::LowBalance => self.low_balance.enabled,
            AlertKind::UnusualSpending => self.unusual_spending.enabled,
            AlertKind::LargeDebit => self.large_debit.enabled,
            AlertKind::GoalCompromised => self.goals.enabled,
            AlertKind::EnvelopeNearlyFull => self.envelopes.enabled,
            AlertKind::Concentration => self.concentration.enabled,
            AlertKind::StaleAccount => self.stale_accounts.enabled,
        }
    }
}
