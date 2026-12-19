use serde::{Deserialize, Serialize};
use wealthfolio_core::assets::loan::LoanFrequency;

use crate::CalculationQuality;

/// The debt ratio the Haut Conseil de stabilité financière asks French lenders to keep new
/// home loans under (borrower insurance included): 35 % of the borrowers' net income. A
/// reference the banks use, shown for information, never a verdict.
pub const HCSF_DEBT_RATIO_REFERENCE: f64 = 0.35;

/// Where a liability stands today.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DebtLoanStatus {
    /// Repaid on a recorded schedule: its payments count in the ratio.
    Active,
    /// Paid off: nothing left to repay.
    Ended,
    /// Tracked by hand, with no schedule: the balance is known, the payment is not.
    NoSchedule,
}

/// One liability, as the Liabilities tab shows it, with what it costs each month.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebtLoan {
    pub id: String,
    pub name: String,
    /// The liability's kind (mortgage, auto_loan…) as stored, when there is one.
    pub liability_type: Option<String>,
    /// The liability's own currency, for the native amounts.
    pub currency: String,
    pub status: DebtLoanStatus,
    /// What is left to repay, in `currency`.
    pub remaining_capital: f64,
    /// The scheduled payment in effect today (principal and interest), in `currency`.
    pub payment_amount: Option<f64>,
    /// Taxes and insurance paid with each payment, in `currency`.
    pub escrow_amount: f64,
    pub frequency: Option<LoanFrequency>,
    /// The payment and its escrow as a monthly amount, in the base currency. `None` when the
    /// loan has no schedule, is paid off, or its currency has no exchange rate.
    pub monthly_payment: Option<f64>,
    /// Percent, as entered (3.5 means 3.5 %).
    pub annual_rate: Option<f64>,
    /// "YYYY-MM-DD": when principal and interest are settled, on the schedule.
    pub end_date: Option<String>,
    /// "YYYY-MM-DD": when the current term ends and the loan is to be renewed.
    pub renewal_date: Option<String>,
}

/// The tracked spending accounts' income the ratio divides by.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IncomeBasis {
    /// The Spending report's income, averaged over the complete months below.
    pub monthly_average: f64,
    pub total: f64,
    pub months: u32,
    /// "YYYY-MM", the first and last complete months counted: the last twelve, or fewer when
    /// the accounts' history is shorter.
    pub from: String,
    pub to: String,
    /// The accounts the Spending report reads, in the Spending settings' order.
    pub accounts: Vec<IncomeAccount>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IncomeAccount {
    pub id: String,
    pub name: String,
}

/// Monthly debt payments over monthly income, and what they rest on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebtRatio {
    /// Currency of every amount but the loans' native ones.
    pub base_currency: String,
    /// `monthly_payments / income.monthly_average`, 0–1 and beyond. Zero without any payment;
    /// `None` when there are payments but no income to divide them by.
    pub ratio: Option<f64>,
    /// The active loans' monthly payments, escrow included, in the base currency.
    pub monthly_payments: f64,
    /// `None` when Spending is off, tracks no account, or has no complete month yet.
    pub income: Option<IncomeBasis>,
    /// [`HCSF_DEBT_RATIO_REFERENCE`].
    pub reference: f64,
    /// What is left to repay on every liability, in the base currency.
    pub remaining_capital: f64,
    /// Largest remaining capital first; paid-off loans last.
    pub loans: Vec<DebtLoan>,
    pub calculation_quality: CalculationQuality,
}

/// A family of asset classes as the profile names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AllocationGroup {
    Equity,
    Bonds,
    Cash,
    Crypto,
    RealEstate,
    /// Commodities, alternatives, and what no class describes.
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AllocationShare {
    pub group: AllocationGroup,
    /// In the base currency.
    pub value: f64,
    /// 0–1 of the total.
    pub share: f64,
}

/// The asset classes of everything held, as the Overview's asset class chart shows them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AllocationSummary {
    pub total_value: f64,
    /// Largest first; groups with nothing held are left out.
    pub shares: Vec<AllocationShare>,
}

/// The risk the portfolio's own history shows, as the Performance tab measures it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RiskSummary {
    /// Annualised, 0–1.
    pub volatility: Option<f64>,
    /// The deepest fall from a peak, negative (−0.12 is a 12 % fall).
    pub max_drawdown: Option<f64>,
    /// "YYYY-MM-DD": the measured period.
    pub from: Option<String>,
    pub to: Option<String>,
}

/// The Treasury tab's precautionary savings: how many months of spending the cash covers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReserveSummary {
    pub months_covered: Option<f64>,
    pub cash: f64,
    pub average_monthly_spending: f64,
    /// "YYYY-MM": the complete months the average spending is taken over.
    pub average_from: Option<String>,
    pub average_to: Option<String>,
}

/// The Overview's concentration score: the invested lines as an equivalent number of equal ones.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConcentrationSummary {
    /// Lines with a positive value; an asset held in several accounts counts once.
    pub lines: usize,
    /// Inverse Herfindahl index of the lines' values.
    pub effective_lines: f64,
    /// 0–1: the ten largest lines' share.
    pub top_ten_share: f64,
}

/// One line per figure, each read from the screen that computes it. Informative only: no
/// advice and no questionnaire, only what the data measures.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinancialProfile {
    pub base_currency: String,
    /// "YYYY-MM-DD", today in the user's timezone.
    pub as_of: String,
    /// `None` when nothing is held.
    pub allocation: Option<AllocationSummary>,
    /// `None` when no account carries performance.
    pub risk: Option<RiskSummary>,
    /// `None` when Spending is off or tracks no account.
    pub reserve: Option<ReserveSummary>,
    pub debt: DebtRatio,
    /// `None` without an invested line, or with a short one.
    pub concentration: Option<ConcentrationSummary>,
}
