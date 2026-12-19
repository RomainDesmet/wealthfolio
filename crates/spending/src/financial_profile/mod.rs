//! Financial profile — the debt ratio of the Liabilities tab, and the Overview's profile: one
//! line each for the asset classes, the risk measured, the precautionary savings, the debt
//! ratio and the concentration. Informative only: every figure is the one its own screen
//! computes (Treasury, Spending, Performance, Overview), read through the same services.

pub(crate) mod debt_ratio;
pub mod model;
pub(crate) mod profile;
pub mod service;

pub use debt_ratio::debt_ratio_of;
pub use model::{
    AllocationGroup, AllocationShare, AllocationSummary, ConcentrationSummary, DebtLoan,
    DebtLoanStatus, DebtRatio, FinancialProfile, IncomeAccount, IncomeBasis, IncomeMonth,
    ReserveSummary, RiskSummary, HCSF_DEBT_RATIO_REFERENCE,
};
pub use service::FinancialProfileService;
