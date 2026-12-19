//! The debt ratio: what the liabilities' schedules take each month, over the income the
//! Spending report counts on the tracked accounts.
use chrono::NaiveDate;
use rust_decimal::prelude::ToPrimitive;
use serde_json::Value;
use wealthfolio_core::assets::loan::{escrow_amount, LoanFrequency};
use wealthfolio_core::assets::AlternativeHolding;

use super::model::{DebtLoan, DebtLoanStatus, IncomeAccount, IncomeBasis, IncomeMonth};
use crate::treasury::TreasuryIncome;

/// Payments a year at `frequency`, as the loan engine schedules them.
pub(crate) fn periods_per_year(frequency: LoanFrequency) -> f64 {
    match frequency {
        LoanFrequency::Monthly => 12.0,
        LoanFrequency::Biweekly | LoanFrequency::AcceleratedBiweekly => 26.0,
    }
}

/// A payment (escrow included) as a monthly amount: a fortnightly 500 is 26 × 500 / 12.
pub(crate) fn monthly_equivalent(payment: f64, escrow: f64, frequency: LoanFrequency) -> f64 {
    (payment + escrow) * periods_per_year(frequency) / 12.0
}

/// One liability of the Liabilities tab, in its own currency. `monthly_payment` is left for
/// the caller to convert.
pub(crate) fn debt_loan(holding: &AlternativeHolding, today: NaiveDate) -> DebtLoan {
    let metadata = holding.metadata.clone().unwrap_or(Value::Null);
    let summary = holding.loan.as_ref();
    let remaining = holding.market_value.abs().to_f64().unwrap_or_default();
    let balance_known = summary.is_none_or(|s| s.balance_source.is_some());
    let payoff = summary.and_then(|s| s.payoff_date);
    let ended = (balance_known && remaining == 0.0) || payoff.is_some_and(|date| date <= today);
    let scheduled = summary.is_some_and(|s| s.scheduled && s.payment_amount.is_some());
    let status = if ended {
        DebtLoanStatus::Ended
    } else if scheduled {
        DebtLoanStatus::Active
    } else {
        DebtLoanStatus::NoSchedule
    };
    let liability_type = ["sub_type", "liability_type"]
        .iter()
        .find_map(|key| metadata.get(*key).and_then(Value::as_str))
        .filter(|kind| !kind.is_empty())
        .map(str::to_string);
    DebtLoan {
        id: holding.id.clone(),
        name: holding.name.clone(),
        liability_type,
        currency: holding.currency.clone(),
        status,
        remaining_capital: if status == DebtLoanStatus::Ended {
            0.0
        } else {
            remaining
        },
        payment_amount: summary.and_then(|s| s.payment_amount),
        escrow_amount: if scheduled {
            escrow_amount(&metadata)
        } else {
            0.0
        },
        frequency: summary.and_then(|s| s.frequency),
        monthly_payment: None,
        annual_rate: summary.and_then(|s| s.annual_rate),
        end_date: payoff.map(|date| date.to_string()),
        renewal_date: summary
            .and_then(|s| s.renewal_maturity)
            .map(|date| date.to_string()),
    }
}

/// The loan's monthly payment in its own currency, when it is repaid on a schedule.
pub(crate) fn native_monthly_payment(loan: &DebtLoan) -> Option<f64> {
    if loan.status != DebtLoanStatus::Active {
        return None;
    }
    Some(monthly_equivalent(
        loan.payment_amount?,
        loan.escrow_amount,
        loan.frequency?,
    ))
}

/// `monthly_payments / monthly_income`. Zero when no liability is open, whatever the
/// income. `None` when there is no income (none known, or none earned) to divide by, and when
/// liabilities are open (`open_loans`: active or without a schedule) yet no payment counts:
/// their payments are unknown, which is not a 0 % ratio.
pub fn debt_ratio_of(
    monthly_payments: f64,
    monthly_income: Option<f64>,
    open_loans: usize,
) -> Option<f64> {
    if monthly_payments <= 0.0 {
        return (open_loans == 0).then_some(0.0);
    }
    monthly_income
        .filter(|income| *income > 0.0)
        .map(|income| monthly_payments / income)
}

/// The middle value, the mean of the two middle ones for an even count; `None` when empty.
pub(crate) fn median(values: &[f64]) -> Option<f64> {
    let mut sorted: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if sorted.is_empty() {
        return None;
    }
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let middle = sorted.len() / 2;
    Some(if sorted.len().is_multiple_of(2) {
        (sorted[middle - 1] + sorted[middle]) / 2.0
    } else {
        sorted[middle]
    })
}

/// The counted income of the complete months the Treasury reserve averages its spending
/// over (the last twelve, or the accounts' whole history when it is shorter), and their
/// median. `income` must start on or before that window's first month.
pub(crate) fn income_basis(income: &TreasuryIncome) -> Option<IncomeBasis> {
    let from = income.reserve.average_from.clone()?;
    let to = income.reserve.average_to.clone()?;
    let months: Vec<IncomeMonth> = income
        .months
        .iter()
        .filter(|month| month.month >= from && month.month <= to)
        .map(|month| IncomeMonth {
            month: month.month.clone(),
            income: month.counted_income,
            total_income: month.income,
        })
        .collect();
    let values: Vec<f64> = months.iter().map(|month| month.income).collect();
    Some(IncomeBasis {
        monthly: median(&values)?,
        months,
        from,
        to,
        accounts: income
            .accounts
            .iter()
            .map(|account| IncomeAccount {
                id: account.id.clone(),
                name: account.name.clone(),
            })
            .collect(),
        excluded_categories: income.excluded_income.clone(),
    })
}

/// Active loans first by remaining capital, then the loans with no schedule, the paid-off
/// ones last.
pub(crate) fn sort_loans(loans: &mut [DebtLoan]) {
    let rank = |status: DebtLoanStatus| match status {
        DebtLoanStatus::Active => 0,
        DebtLoanStatus::NoSchedule => 1,
        DebtLoanStatus::Ended => 2,
    };
    loans.sort_by(|a, b| {
        rank(a.status).cmp(&rank(b.status)).then(
            b.remaining_capital
                .partial_cmp(&a.remaining_capital)
                .unwrap_or(std::cmp::Ordering::Equal),
        )
    });
}

#[cfg(test)]
#[path = "debt_ratio_tests.rs"]
mod tests;
