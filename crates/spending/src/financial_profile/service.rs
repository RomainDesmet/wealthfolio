use std::collections::HashMap;
use std::sync::Arc;

use anyhow::Result;
use chrono::{Months, NaiveDate};
use rust_decimal::prelude::{FromPrimitive, ToPrimitive};
use rust_decimal::Decimal;
use wealthfolio_core::accounts::AccountPurpose;
use wealthfolio_core::assets::{AlternativeAssetServiceTrait, AssetKind};
use wealthfolio_core::fx::FxServiceTrait;
use wealthfolio_core::portfolio::allocation::AllocationServiceTrait;
use wealthfolio_core::portfolio::holdings::HoldingsServiceTrait;
use wealthfolio_core::portfolio::performance::{
    PerformanceServiceTrait, PerformanceSummaryProfile,
};
use wealthfolio_core::portfolios::{AccountScope, PortfolioServiceTrait};
use wealthfolio_core::utils::time_utils::{parse_user_timezone_or_default, user_today};

use super::debt_ratio::{
    debt_loan, debt_ratio_of, income_basis, native_monthly_payment, sort_loans,
};
use super::model::{DebtLoanStatus, DebtRatio, FinancialProfile, HCSF_DEBT_RATIO_REFERENCE};
use super::profile::{assemble_profile, ProfileSources};
use crate::treasury::{TreasuryIncome, TreasuryService};

/// The debt ratio and the financial profile, read from the services behind the Liabilities,
/// Treasury, Overview and Performance screens so that every figure matches its screen.
pub struct FinancialProfileService {
    alternative_assets: Arc<dyn AlternativeAssetServiceTrait>,
    allocation: Arc<dyn AllocationServiceTrait>,
    holdings: Arc<dyn HoldingsServiceTrait>,
    performance: Arc<dyn PerformanceServiceTrait>,
    portfolios: Arc<dyn PortfolioServiceTrait>,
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
        fx: Arc<dyn FxServiceTrait>,
        treasury: Arc<TreasuryService>,
    ) -> Self {
        Self {
            alternative_assets,
            allocation,
            holdings,
            performance,
            portfolios,
            fx,
            treasury,
        }
    }

    /// Monthly debt payments over monthly income, today. `timezone` (IANA name, may be empty)
    /// decides today and the months, as in the Treasury tab.
    pub async fn debt_ratio(&self, timezone: &str, base_currency: &str) -> Result<DebtRatio> {
        let today = user_today(parse_user_timezone_or_default(timezone));
        let income = self.treasury_income(today, timezone, base_currency).await;
        self.assemble_debt_ratio(income.as_ref(), today, base_currency)
    }

    /// Every line of the profile, for all the accounts. A line whose source fails is left
    /// empty (and logged) rather than failing the others.
    pub async fn profile(&self, timezone: &str, base_currency: &str) -> Result<FinancialProfile> {
        let today = user_today(parse_user_timezone_or_default(timezone));
        let invested = logged(
            "holdings accounts",
            self.portfolios.resolve_account_scope_for_purpose(
                &AccountScope::All,
                base_currency,
                AccountPurpose::Holdings,
            ),
        );
        let measured = logged(
            "performance accounts",
            self.portfolios.resolve_account_scope_for_purpose(
                &AccountScope::All,
                base_currency,
                AccountPurpose::Performance,
            ),
        );

        let allocations = async {
            let Some(invested) = invested.as_ref() else {
                return Ok(None);
            };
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
            let Some(invested) = invested.as_ref().filter(|s| !s.account_ids.is_empty()) else {
                return Ok(None);
            };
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
            let Some(measured) = measured.as_ref().filter(|s| !s.account_ids.is_empty()) else {
                return Ok(None);
            };
            // The summary, without the daily series the risk lines do not show. The tracking
            // modes and account types are read by the engine itself.
            self.performance
                .calculate_performance_summary_for_accounts(
                    &measured.scope_id,
                    &measured.account_ids,
                    base_currency,
                    &HashMap::new(),
                    &HashMap::new(),
                    Some(risk_period_start(today)),
                    Some(today),
                    PerformanceSummaryProfile::Full,
                )
                .await
                .map(Some)
        };
        let treasury = self.treasury_income(today, timezone, base_currency);
        let (allocations, holdings, performance, treasury) =
            futures::join!(allocations, holdings, performance, treasury);

        let debt = logged(
            "liabilities",
            self.assemble_debt_ratio(treasury.as_ref(), today, base_currency),
        );
        Ok(assemble_profile(ProfileSources {
            base_currency: base_currency.to_string(),
            as_of: today.to_string(),
            allocations: logged("allocations", allocations).flatten(),
            holdings: logged("holdings", holdings).flatten(),
            performance: logged("performance", performance).flatten(),
            treasury,
            debt,
        }))
    }

    /// The Treasury tab's months and reserve, light: no daily balances, transfers, charges or
    /// forecast. `None` (logged) when it fails.
    async fn treasury_income(
        &self,
        today: NaiveDate,
        timezone: &str,
        base_currency: &str,
    ) -> Option<TreasuryIncome> {
        logged(
            "treasury",
            self.treasury
                .income_and_reserve(today, timezone, base_currency)
                .await,
        )
    }

    fn assemble_debt_ratio(
        &self,
        treasury: Option<&TreasuryIncome>,
        today: NaiveDate,
        base_currency: &str,
    ) -> Result<DebtRatio> {
        // The income's missing rates first: an income left out for want of a rate lowers
        // the ratio's divisor, the card says so.
        let mut quality = treasury
            .map(|t| t.calculation_quality.clone())
            .unwrap_or_default();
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
        let open_loans = loans
            .iter()
            .filter(|loan| loan.status != DebtLoanStatus::Ended)
            .count();
        let income = treasury.and_then(income_basis);
        Ok(DebtRatio {
            base_currency: base_currency.to_string(),
            ratio: debt_ratio_of(
                monthly_payments,
                income.as_ref().map(|basis| basis.monthly),
                open_loans,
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
