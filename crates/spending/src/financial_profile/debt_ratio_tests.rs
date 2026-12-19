use chrono::{NaiveDate, TimeZone, Utc};
use rust_decimal::Decimal;
use serde_json::json;
use wealthfolio_core::assets::loan::{LoanBalanceSource, LoanFrequency, LoanSummary};
use wealthfolio_core::assets::{AlternativeHolding, AssetKind};

use super::*;
use crate::treasury::{
    TreasuryAccount, TreasuryFlows, TreasuryMonth, TreasuryReport, TreasuryReserve,
};

fn date(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

fn summary(payment: Option<f64>, frequency: LoanFrequency) -> LoanSummary {
    LoanSummary {
        balance_source: Some(LoanBalanceSource::Schedule),
        scheduled: payment.is_some(),
        original_amount: Some(200_000.0),
        annual_rate: Some(3.2),
        payment_amount: payment,
        frequency: payment.map(|_| frequency),
        payoff_date: Some(date("2045-06-01")),
        renewal_maturity: None,
    }
}

fn liability(id: &str, balance: i64, loan: Option<LoanSummary>) -> AlternativeHolding {
    AlternativeHolding {
        id: id.to_string(),
        kind: AssetKind::Liability,
        name: format!("Loan {id}"),
        symbol: "Liability".to_string(),
        currency: "EUR".to_string(),
        market_value: Decimal::from(balance),
        purchase_price: None,
        purchase_date: None,
        unrealized_gain: None,
        unrealized_gain_pct: None,
        valuation_date: Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0).unwrap(),
        metadata: Some(json!({ "sub_type": "mortgage" })),
        linked_asset_id: None,
        notes: None,
        loan,
    }
}

const TODAY: &str = "2026-12-19";

fn monthly(holding: &AlternativeHolding) -> Option<f64> {
    native_monthly_payment(&debt_loan(holding, date(TODAY)))
}

#[test]
fn several_loans_add_their_monthly_payments() {
    let mortgage = liability(
        "a",
        180_000,
        Some(summary(Some(900.0), LoanFrequency::Monthly)),
    );
    let car = liability(
        "b",
        12_000,
        Some(summary(Some(300.0), LoanFrequency::Biweekly)),
    );
    let payments = monthly(&mortgage).unwrap() + monthly(&car).unwrap();
    // 900 a month, and 26 fortnightly 300 spread over twelve months: 650.
    assert!((payments - 1_550.0).abs() < 1e-9, "{payments}");
    let ratio = debt_ratio_of(payments, Some(5_000.0)).unwrap();
    assert!((ratio - 0.31).abs() < 1e-9, "{ratio}");
}

#[test]
fn escrow_counts_with_the_payment() {
    let mut mortgage = liability(
        "a",
        150_000,
        Some(summary(Some(800.0), LoanFrequency::Monthly)),
    );
    mortgage.metadata = Some(json!({ "sub_type": "mortgage", "escrow_amount": "45.5" }));
    let loan = debt_loan(&mortgage, date(TODAY));
    assert_eq!(loan.escrow_amount, 45.5);
    assert_eq!(native_monthly_payment(&loan), Some(845.5));
    assert_eq!(loan.liability_type.as_deref(), Some("mortgage"));
}

#[test]
fn an_interest_only_loan_counts_its_interest_payment() {
    // 100 000 at 3 % in fine: 250 a month, the capital stays whole until the end.
    let mut loan = summary(Some(250.0), LoanFrequency::Monthly);
    loan.payoff_date = None;
    let in_fine = liability("a", 100_000, Some(loan));
    let line = debt_loan(&in_fine, date(TODAY));
    assert_eq!(line.status, DebtLoanStatus::Active);
    assert_eq!(line.remaining_capital, 100_000.0);
    assert_eq!(line.end_date, None);
    assert_eq!(native_monthly_payment(&line), Some(250.0));
}

#[test]
fn ended_loans_take_nothing() {
    let repaid = liability("a", 0, Some(summary(Some(500.0), LoanFrequency::Monthly)));
    let mut past = summary(Some(500.0), LoanFrequency::Monthly);
    past.payoff_date = Some(date("2026-11-01"));
    let settled = liability("b", 1_200, Some(past));
    for holding in [&repaid, &settled] {
        let line = debt_loan(holding, date(TODAY));
        assert_eq!(line.status, DebtLoanStatus::Ended, "{}", holding.id);
        assert_eq!(line.remaining_capital, 0.0);
        assert_eq!(native_monthly_payment(&line), None);
    }
}

#[test]
fn a_manual_liability_shows_its_balance_but_no_payment() {
    let manual = liability("a", 4_000, Some(summary(None, LoanFrequency::Monthly)));
    let line = debt_loan(&manual, date(TODAY));
    assert_eq!(line.status, DebtLoanStatus::NoSchedule);
    assert_eq!(line.remaining_capital, 4_000.0);
    assert_eq!(native_monthly_payment(&line), None);
    // A liability with no balance at all is not taken for a repaid one.
    let mut unknown = summary(None, LoanFrequency::Monthly);
    unknown.balance_source = None;
    let line = debt_loan(&liability("b", 0, Some(unknown)), date(TODAY));
    assert_eq!(line.status, DebtLoanStatus::NoSchedule);
}

#[test]
fn zero_income_gives_no_ratio_unless_there_is_no_debt() {
    assert_eq!(debt_ratio_of(900.0, Some(0.0)), None);
    assert_eq!(debt_ratio_of(900.0, None), None);
    assert_eq!(debt_ratio_of(0.0, Some(0.0)), Some(0.0));
    assert_eq!(debt_ratio_of(0.0, None), Some(0.0));
    assert_eq!(debt_ratio_of(0.0, Some(3_000.0)), Some(0.0));
}

#[test]
fn loans_sort_active_first_by_capital() {
    let mut loans: Vec<_> = [
        liability(
            "ended",
            0,
            Some(summary(Some(100.0), LoanFrequency::Monthly)),
        ),
        liability(
            "small",
            5_000,
            Some(summary(Some(100.0), LoanFrequency::Monthly)),
        ),
        liability(
            "manual",
            90_000,
            Some(summary(None, LoanFrequency::Monthly)),
        ),
        liability(
            "big",
            150_000,
            Some(summary(Some(700.0), LoanFrequency::Monthly)),
        ),
    ]
    .iter()
    .map(|holding| debt_loan(holding, date(TODAY)))
    .collect();
    sort_loans(&mut loans);
    let order: Vec<_> = loans.iter().map(|loan| loan.id.as_str()).collect();
    assert_eq!(order, ["big", "small", "manual", "ended"]);
}

fn month(key: &str, income: f64) -> TreasuryMonth {
    TreasuryMonth {
        month: key.to_string(),
        start_date: format!("{key}-01"),
        end_date: format!("{key}-28"),
        opening_balance: 0.0,
        closing_balance: 0.0,
        flows: TreasuryFlows {
            income,
            ..TreasuryFlows::default()
        },
    }
}

fn report(months: Vec<TreasuryMonth>, from: Option<&str>, to: Option<&str>) -> TreasuryReport {
    TreasuryReport {
        base_currency: "EUR".to_string(),
        calculation_quality: Default::default(),
        account_ids: vec!["current".to_string()],
        start_date: "2025-12-01".to_string(),
        end_date: TODAY.to_string(),
        opening_balance: 0.0,
        closing_balance: 0.0,
        flows: TreasuryFlows::default(),
        months,
        daily_balances: vec![],
        accounts: vec![TreasuryAccount {
            id: "current".to_string(),
            name: "Current account".to_string(),
            account_type: "CASH".to_string(),
            group: None,
            currency: "EUR".to_string(),
            level: crate::treasury::LiquidityLevel::Immediate,
            level_is_set: false,
            balances: vec![],
            closing_balance: 0.0,
        }],
        reserve: TreasuryReserve {
            average_from: from.map(str::to_string),
            average_to: to.map(str::to_string),
            ..TreasuryReserve::default()
        },
        transfers: vec![],
        transfer_accounts: vec![],
        charges: vec![],
        forecast: Default::default(),
    }
}

#[test]
fn income_averages_the_complete_months_only() {
    // December 2025 is before the window, December 2026 is still running.
    let mut months = vec![month("2025-12", 99_999.0)];
    for index in 1..=11 {
        months.push(month(&format!("2026-{index:02}"), 3_000.0));
    }
    months.push(month("2026-12", 50_000.0));
    let basis = income_basis(&report(months, Some("2026-01"), Some("2026-11"))).unwrap();
    assert_eq!(basis.months, 11);
    assert_eq!(basis.total, 33_000.0);
    assert_eq!(basis.monthly_average, 3_000.0);
    assert_eq!(
        (basis.from.as_str(), basis.to.as_str()),
        ("2026-01", "2026-11")
    );
    assert_eq!(basis.accounts[0].name, "Current account");
}

#[test]
fn no_complete_month_means_no_income() {
    let partial = report(vec![month("2026-12", 2_000.0)], None, None);
    assert_eq!(income_basis(&partial), None);
}
