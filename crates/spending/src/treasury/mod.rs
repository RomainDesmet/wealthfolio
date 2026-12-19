//! Treasury — the cash balance of the tracked spending accounts over a period, month by
//! month, explained by the spending report's own flows: income, spending, saving, and what
//! the spending figures leave out on purpose. Powers the dashboard's Treasury tab.

pub mod model;
pub mod service;

pub use model::{
    TreasuryDailyBalance, TreasuryFlows, TreasuryMonth, TreasuryReport, TreasuryRequest,
};
pub use service::TreasuryService;
