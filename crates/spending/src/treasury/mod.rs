//! Treasury — the cash balance of the tracked spending accounts over a period, month by
//! month, explained by the spending report's own flows: income, spending, saving, and what
//! the spending figures leave out on purpose. Also how many months of spending the cash
//! covers, where it sits (current account, savings, locked savings, cards), the transfers
//! between the user's own accounts, the interest, fees and taxes the accounts bore, and
//! a forecast of the next weeks from the recurring operations found in the history.
//! Powers the dashboard's Treasury tab.

pub(crate) mod counted_income;
pub mod goal_spending;
pub mod levels;
pub mod model;
pub mod recurring;
pub mod service;

pub use goal_spending::TreasuryGoalSpending;
pub use model::{
    LiquidityLevel, TreasuryAccount, TreasuryAccountForecast, TreasuryCounterpart,
    TreasuryDailyBalance, TreasuryExpectedOperation, TreasuryFlows, TreasuryForecast,
    TreasuryForecastPath, TreasuryIncome, TreasuryIncomeAccount, TreasuryIncomeMonth,
    TreasuryMonth, TreasuryRecurrence, TreasuryReport, TreasuryRequest, TreasuryReserve,
    TreasuryReservePoint, TreasurySettings, TreasurySettingsUpdate, TreasuryTransfer,
    TreasuryYearCharges,
};
pub use recurring::RecurrenceCadence;
pub use service::TreasuryService;
