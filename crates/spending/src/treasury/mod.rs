//! Treasury — the cash balance of the tracked spending accounts over a period, month by
//! month, explained by the spending report's own flows: income, spending, saving, and what
//! the spending figures leave out on purpose. Also how many months of spending the cash
//! covers, where it sits (current account, savings, locked savings, cards), the transfers
//! between the user's own accounts, and the interest, fees and taxes the accounts bore.
//! Powers the dashboard's Treasury tab.

pub mod levels;
pub mod model;
pub mod service;

pub use model::{
    LiquidityLevel, TreasuryAccount, TreasuryCounterpart, TreasuryDailyBalance, TreasuryFlows,
    TreasuryMonth, TreasuryReport, TreasuryRequest, TreasuryReserve, TreasuryReservePoint,
    TreasurySettings, TreasurySettingsUpdate, TreasuryTransfer, TreasuryYearCharges,
};
pub use service::TreasuryService;
