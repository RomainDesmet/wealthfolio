//! Alerts — Finary-like warnings shown in the Health Center: a balance the Treasury
//! forecast takes under zero, an unusual month of spending, a large debit, a compromised
//! goal, an envelope's versements ceiling nearly used, a stock held directly weighing heavily, an
//! account no longer updated. Each is read from the figures another screen already computes, on demand,
//! and can be dismissed until its figure moves materially.

mod checks;
pub mod freshness;
pub mod model;
pub mod service;

pub use checks::{material_change, split_dismissed};
pub use freshness::{AlertsFreshness, AlertsInvalidatingSink};
pub use model::{
    Alert, AlertCounts, AlertDismissal, AlertDismissals, AlertKind, AlertSettings, AlertSeverity,
    AlertUnit, AlertsReport, ConcentrationSettings, EnvelopeSettings, LargeDebitSettings,
    LowBalanceSettings, StaleAccountSettings, ToggleSettings, UnusualSpendingSettings,
};
pub use service::{AlertSources, AlertStore, AlertsService};
