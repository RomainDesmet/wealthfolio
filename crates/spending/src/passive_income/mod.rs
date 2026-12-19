//! Passive income — the interest and dividends expected over the next twelve months, month
//! by month, beside the Income tab's history. Interest comes from the Treasury tab's
//! recurring operations, read from the interest received; dividends from each holding's
//! past ones and the quantity held today. What a company announced is confirmed, the rest
//! is an estimate and says so.

pub(crate) mod dividends;
pub(crate) mod forecast;
pub(crate) mod interest;
pub mod model;
pub mod service;

pub use model::{
    PassiveIncomeForecast, PassiveIncomeMonth, PassiveIncomePayment, PassiveIncomeSource,
    PaymentCadence, PaymentStatus,
};
pub use service::PassiveIncomeService;
