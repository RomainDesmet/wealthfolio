use std::collections::HashMap;
use std::sync::Arc;

use anyhow::Result;
use chrono::{Datelike, Duration, Months, NaiveDate};
use rust_decimal::prelude::{FromPrimitive, ToPrimitive};
use rust_decimal::Decimal;
use wealthfolio_core::accounts::{AccountPurpose, AccountServiceTrait};
use wealthfolio_core::assets::{AlternativeAssetServiceTrait, AssetKind};
use wealthfolio_core::fx::FxServiceTrait;
use wealthfolio_core::portfolio::allocation::AllocationServiceTrait;
use wealthfolio_core::portfolio::holdings::HoldingsServiceTrait;
use wealthfolio_core::portfolio::performance::PerformanceServiceTrait;
use wealthfolio_core::portfolios::{AccountScope, PortfolioServiceTrait};
use wealthfolio_core::utils::time_utils::{
    local_date_start_utc, parse_user_timezone_or_default, user_today,
};

use super::debt_ratio::{
    debt_loan, debt_ratio_of, income_basis, native_monthly_payment, sort_loans,
};
use super::model::{DebtRatio, FinancialProfile, HCSF_DEBT_RATIO_REFERENCE};
use super::profile::{allocation_summary, line_concentration, reserve_summary, risk_summary};
use crate::treasury::{TreasuryReport, TreasuryRequest, TreasuryService};
use crate::CalculationQuality;

/// The debt ratio and the financial profile, read from the services behind the Liabilities,
/// Treasury, Overview and Performance screens so that every figure matches its screen.
pub struct FinancialProfileService {
    alternative_assets: Arc<dyn AlternativeAssetServiceTrait>,
    allocation: Arc<dyn AllocationServiceTrait>,
    holdings: Arc<dyn HoldingsServiceTrait>,
    performance: Arc<dyn PerformanceServiceTrait>,
    portfolios: Arc<dyn PortfolioServiceTrait>,
    accounts: Arc<dyn AccountServiceTrait>,
    fx: Arc<dyn FxServiceTrait>,
    treasury: Arc<TreasuryService>,
}

impl FinancialProfileService {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        alternative_assets: Arc<dyn AlternativeAssetServiceTrait>,
        allocation: Arc<dyn AllocationServiceTrait>,
        holdings: Arc<dyn HoldingsServiceTrait>,
        performance: Arc<dyn PerformanceServiceTrait>,
        portfolios: Arc<dyn PortfolioServiceTrait>,
        accounts: Arc<dyn AccountServiceTrait>,
        fx: Arc<dyn FxServiceTrait>,
        treasury: Arc<TreasuryService>,
    ) -> Self {
        Self {
            alternative_assets,
            allocation,
            holdings,
            performance,
            portfolios,
            accounts,
            fx,
            treasury,
        }
    }

    /// Monthly debt payments over monthly income, today. `timezone` (IANA name, may be empty)
    /// decides today and the months, as in the Treasury tab.
    pub async fn debt_ratio(&self, timezone: &str, base_currency: &str) -> Result<DebtRatio> {
        let today = user_today(parse_user_timezone_or_default(timezone));
        let report = self.treasury_report(today, timezone, base_currency).await;
        self.assemble_debt_ratio(report.as_ref(), today, base_currency)
    }

    /// Every line of the profile, for all the accounts. A line whose source fails is left
    /// empty (and logged) rather than failing the others.
    pub async fn profile(&self, timezone: &str, base_currency: &str) -> Result<FinancialProfile> {
        let today = user_today(parse_user_timezone_or_default(timezone));
        let invested = self.portfolios.resolve_account_scope_for_purpose(
            &AccountScope::All,
            base_currency,
            AccountPurpose::Holdings,
        )?;
        let measured = self.portfolios.resolve_account_scope_for_purpose(
            &AccountScope::All,
            base_currency,
            AccountPurpose::Performance,
        )?;

        let allocations = async {
            match invested.account_ids.as_slice() {
                [] => Ok(None),
                [single] => self
                    .allocation
                    .get_portfolio_allocations(single, base_currency)
                    .await
                    .map(Some),
                ids => self
                    .allocation
                    .get_portfolio_allocations_for_accounts(ids, base_currency, &invested.scope_id)
                    .await
                    .map(Some),
            }
        };
        let holdings = async {
            if invested.account_ids.is_empty() {
                return Ok(None);
            }
            self.holdings
                .get_holdings_scope(
                    &invested.account_ids,
                    base_currency,
                    &invested.scope_id,
                    false,
                )
                .await
                .map(Some)
        };
        let performance = async {
            if measured.account_ids.is_empty() {
                return Ok(None);
            }
            let accounts = self.accounts.get_non_archived_accounts()?;
            let mut tracking_modes = HashMap::new();
            let mut account_types = HashMap::new();
            for account in accounts
                .into_iter()
                .filter(|a| measured.account_ids.contains(&a.id))
            {
                tracking_modes.insert(account.id.clone(), account.tracking_mode);
                account_types.insert(account.id, account.account_type);
            }
            self.performance
                .calculate_performance_history_for_accounts(
                    &measured.scope_id,
                    &measured.account_ids,
                    base_currency,
                    &tracking_modes,
                    &account_types,
                    Some(risk_period_start(today)),
                    Some(today),
                )
                .await
                .map(Some)
        };
        let treasury = self.treasury_report(today, timezone, base_currency);
        let (allocations, holdings, performance, treasury) =
            futures::join!(allocations, holdings, performance, treasury);

        let allocations = logged("allocations", allocations).flatten();
        let holdings = logged("holdings", holdings).flatten();
        let performance = logged("performance", performance).flatten();
        Ok(FinancialProfile {
            base_currency: base_currency.to_string(),
            as_of: today.to_string(),
            allocation: allocations
                .as_ref()
                .and_then(|a| allocation_summary(&a.asset_classes)),
            risk: performance.as_ref().and_then(risk_summary),
            reserve: treasury
                .as_ref()
                .filter(|report| !report.account_ids.is_empty())
                .map(|report| reserve_summary(&report.reserve)),
            debt: self.assemble_debt_ratio(treasury.as_ref(), today, base_currency)?,
            concentration: holdings
                .as_ref()
                .and_then(|scope| line_concentration(&scope.holdings)),
        })
    }

    /// The Treasury report from the first day of the month twelve months back to today: its
    /// months hold the Spending income of the reserve's complete months, its reserve stands
    /// today. `None` (logged) when it fails.
    async fn treasury_report(
        &self,
        today: NaiveDate,
        timezone: &str,
        base_currency: &str,
    ) -> Option<TreasuryReport> {
        logged(
            "treasury",
            self.try_treasury_report(today, timezone, base_currency)
                .await,
        )
    }

    async fn try_treasury_report(
        &self,
        today: NaiveDate,
        timezone: &str,
        base_currency: &str,
    ) -> Result<TreasuryReport> {
        let tz = parse_user_timezone_or_default(timezone);
        let first = today
            .with_day(1)
            .and_then(|day| day.checked_sub_months(Months::new(12)))
            .unwrap_or(today);
        let start = local_date_start_utc(first, tz)?;
        let end = local_date_start_utc(today + Duration::days(1), tz)? - Duration::milliseconds(1);
        self.treasury
            .report(
                TreasuryRequest {
                    start_date: start.to_rfc3339(),
                    end_date: end.to_rfc3339(),
                    account_ids: None,
                },
                timezone,
                base_currency,
            )
            .await
    }

    fn assemble_debt_ratio(
        &self,
        treasury: Option<&TreasuryReport>,
        today: NaiveDate,
        base_currency: &str,
    ) -> Result<DebtRatio> {
        let mut quality = CalculationQuality::default();
        let mut loans: Vec<_> = self
            .alternative_assets
            .get_alternative_holdings()?
            .iter()
            .filter(|holding| holding.kind == AssetKind::Liability)
            .map(|holding| debt_loan(holding, today))
            .collect();
        let mut monthly_payments = 0.0;
        let mut remaining_capital = 0.0;
        for loan in &mut loans {
            let to_base = |amount: f64| -> Option<f64> {
                crate::fx::convert(
                    self.fx.as_ref(),
                    Decimal::from_f64(amount)?,
                    &loan.currency,
                    base_currency,
                    today,
                )?
                .to_f64()
            };
            let capital = to_base(loan.remaining_capital);
            let monthly = native_monthly_payment(loan).map(to_base);
            if capital.is_none() || matches!(monthly, Some(None)) {
                quality.record_missing(&loan.currency);
            }
            remaining_capital += capital.unwrap_or_default();
            loan.monthly_payment = monthly.flatten();
            monthly_payments += loan.monthly_payment.unwrap_or_default();
        }
        sort_loans(&mut loans);
        let income = treasury.and_then(income_basis);
        Ok(DebtRatio {
            base_currency: base_currency.to_string(),
            ratio: debt_ratio_of(
                monthly_payments,
                income.as_ref().map(|basis| basis.monthly_average),
            ),
            monthly_payments,
            income,
            reference: HCSF_DEBT_RATIO_REFERENCE,
            remaining_capital,
            loans,
            calculation_quality: quality,
        })
    }
}

/// The risk lines cover the last year, the Performance tab's "1Y" period.
fn risk_period_start(today: NaiveDate) -> NaiveDate {
    today.checked_sub_months(Months::new(12)).unwrap_or(today)
}

fn logged<T, E: std::fmt::Display>(source: &str, result: std::result::Result<T, E>) -> Option<T> {
    result
        .map_err(|error| log::warn!("Financial profile: {source} unavailable: {error}"))
        .ok()
}
