//! Income forecast tool: the interest and dividends expected over the next twelve months,
//! as the Income tab shows them.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;
use wealthfolio_core::accounts::AccountPurpose;
use wealthfolio_core::utils::time_utils::parse_user_timezone_or_default;
use wealthfolio_spending::passive_income::{PassiveIncomeSource, PaymentCadence, PaymentStatus};

use crate::env::AgentEnvironment;
use crate::scope::AgentScope;
use crate::tool::{AgentTool, AgentToolAccess, AgentToolError, AgentToolResult};
use crate::tools::account_scope::portfolio_account_ids;

/// The payments listed at most; the months and totals count them all.
const MAX_PAYMENTS: usize = 60;

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GetIncomeForecastArgs {
    /// Narrows the forecast to these accounts; all the income accounts without it.
    account_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct MonthDto {
    month: String,
    interest: f64,
    dividends: f64,
    confirmed: f64,
    estimated: f64,
    total: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PaymentDto {
    date: String,
    /// False: `date` is the ex-dividend date, the payment follows it.
    date_is_payment: bool,
    source: PassiveIncomeSource,
    status: PaymentStatus,
    amount_is_known: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    cadence: Option<PaymentCadence>,
    account_name: String,
    /// The holding's name, or the bank's wording for interest (none when it gave none).
    #[serde(skip_serializing_if = "String::is_empty")]
    label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    symbol: Option<String>,
    amount: f64,
    native_amount: f64,
    native_currency: String,
}

pub struct GetIncomeForecast;

fn execution_error(error: impl std::fmt::Display) -> AgentToolError {
    AgentToolError::ExecutionFailed(error.to_string())
}

#[async_trait::async_trait]
impl AgentTool for GetIncomeForecast {
    fn name(&self) -> &'static str {
        "get_income_forecast"
    }

    fn description(&self) -> &'static str {
        "Passive income expected over the next twelve months (from tomorrow: the current month's remaining days and the eleven after it, or the twelve after it on a month's last day), month by month and payment by payment, in the base currency: interest from the savings accounts' recurring interest payments, dividends from each holding's past dividends and the quantity held today. Each payment is either confirmed (an announced dividend, a dividend whose ex-date has passed, or a payment already recorded with a date to come) or estimated (extrapolated from past payments). Dividends are before withholding tax when they come from market data or the withholding is recorded, as recorded otherwise. Present estimates as estimates, never as certain, and give no investment advice. dividendLookupsFailed lists holdings whose dividends could not be checked."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "accountIds": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Only these accounts. Defaults to every income account of the portfolio."
                }
            },
            "additionalProperties": false
        })
    }

    fn required_scopes(&self) -> &'static [AgentScope] {
        &[AgentScope::HoldingsRead]
    }

    fn access_level(&self) -> AgentToolAccess {
        AgentToolAccess::Read
    }

    async fn call(
        &self,
        env: Arc<dyn AgentEnvironment>,
        args: Value,
    ) -> Result<AgentToolResult, AgentToolError> {
        let args: GetIncomeForecastArgs = serde_json::from_value(args)?;
        let service = env.passive_income_service().ok_or_else(|| {
            AgentToolError::ExecutionFailed(
                "The income forecast is not available in this environment".to_string(),
            )
        })?;
        let mut account_ids = portfolio_account_ids(env.as_ref(), AccountPurpose::Income)?;
        if let Some(requested) = &args.account_ids {
            account_ids.retain(|id| requested.contains(id));
        }
        let settings = env
            .settings_service()
            .get_settings()
            .map_err(execution_error)?;
        let timezone = parse_user_timezone_or_default(&settings.timezone).to_string();
        let forecast = service
            .forecast(&account_ids, &timezone, &env.base_currency())
            .await
            .map_err(execution_error)?;

        let months: Vec<MonthDto> = forecast
            .months
            .iter()
            .map(|m| MonthDto {
                month: m.month.clone(),
                interest: m.interest_confirmed + m.interest_estimated,
                dividends: m.dividends_confirmed + m.dividends_estimated,
                confirmed: m.interest_confirmed + m.dividends_confirmed,
                estimated: m.interest_estimated + m.dividends_estimated,
                total: m.total,
            })
            .collect();
        let payments: Vec<PaymentDto> = forecast
            .payments
            .iter()
            .take(MAX_PAYMENTS)
            .map(|p| PaymentDto {
                date: p.date.clone(),
                date_is_payment: p.date_is_payment,
                source: p.source,
                status: p.status,
                amount_is_known: p.amount_is_known,
                cadence: p.cadence,
                account_name: p.account_name.clone(),
                label: p.label.clone(),
                symbol: p.symbol.clone(),
                amount: p.amount,
                native_amount: p.native_amount,
                native_currency: p.native_currency.clone(),
            })
            .collect();
        Ok(AgentToolResult {
            content: json!({
            "currency": forecast.base_currency,
            "from": forecast.start_date,
            "to": forecast.end_date,
            "total": forecast.total,
            "interestTotal": forecast.interest_total,
            "dividendsTotal": forecast.dividends_total,
            "confirmedTotal": forecast.confirmed_total,
            "estimatedTotal": forecast.total - forecast.confirmed_total,
            "months": months,
            "payments": payments,
            "paymentCount": forecast.payments.len(),
            "truncated": forecast.payments.len() > MAX_PAYMENTS,
            "dividendLookupsFailed": forecast.dividend_lookups_failed,
            "missingExchangeRates": forecast.calculation_quality.missing_fx_currencies,
            }),
        })
    }
}
