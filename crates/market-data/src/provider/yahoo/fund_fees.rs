//! A fund's expense ratio (frais courants), from Yahoo's quoteSummary fund
//! modules. Asked separately from the profile, and only for ETFs and mutual
//! funds, so a module Yahoo lacks never costs the rest of the profile.

use serde::Deserialize;

use super::models::YahooPriceDetail;
use crate::models::ExpenseRatioRead;

/// The quoteSummary modules this reads.
pub(super) const FUND_MODULES: &str = "fundProfile,defaultKeyStatistics";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FundModulesResponse {
    quote_summary: FundModulesSummary,
}

#[derive(Debug, Deserialize)]
struct FundModulesSummary {
    #[serde(default)]
    result: Option<Vec<FundModulesResult>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FundModulesResult {
    fund_profile: Option<FundProfile>,
    default_key_statistics: Option<KeyStatistics>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FundProfile {
    fees_expenses_investment: Option<FeesExpenses>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FeesExpenses {
    annual_report_expense_ratio: Option<YahooPriceDetail>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeyStatistics {
    annual_report_expense_ratio: Option<YahooPriceDetail>,
}

/// What a non-2xx answer means: 404 is « no such fund data », anything
/// else (rate limit, server error, refused) a failed request.
pub(super) fn outcome_of_status(status: u16) -> ExpenseRatioRead {
    if status == 404 {
        ExpenseRatioRead::NotFound
    } else {
        ExpenseRatioRead::Failed
    }
}

/// The expense ratio as a fraction (`0.0022` is 0,22 %), from the fund
/// profile, else the key statistics, with how the read went. A figure
/// outside 0 to 10 % reads as an error of unit and is dropped; an answer
/// that cannot be read is a failure, not « no ratio ».
pub(super) fn expense_ratio(response_text: &str) -> (Option<f64>, ExpenseRatioRead) {
    let Ok(response) = serde_json::from_str::<FundModulesResponse>(response_text) else {
        return (None, ExpenseRatioRead::Failed);
    };
    let Some(result) = response
        .quote_summary
        .result
        .and_then(|results| results.into_iter().next())
    else {
        return (None, ExpenseRatioRead::NotFound);
    };
    let from_profile = result
        .fund_profile
        .and_then(|p| p.fees_expenses_investment)
        .and_then(|f| f.annual_report_expense_ratio)
        .and_then(|d| d.raw);
    let from_statistics = result
        .default_key_statistics
        .and_then(|s| s.annual_report_expense_ratio)
        .and_then(|d| d.raw);
    match from_profile
        .or(from_statistics)
        .filter(|ratio| ratio.is_finite() && *ratio >= 0.0 && *ratio <= 0.1)
    {
        Some(ratio) => (Some(ratio), ExpenseRatioRead::Found),
        None => (None, ExpenseRatioRead::NotFound),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_fund_profile_ratio_first() {
        let json = r#"{"quoteSummary":{"result":[{
            "fundProfile":{"feesExpensesInvestment":{"annualReportExpenseRatio":{"raw":0.0022,"fmt":"0.22%"}}},
            "defaultKeyStatistics":{"annualReportExpenseRatio":{"raw":0.0030,"fmt":"0.30%"}}
        }],"error":null}}"#;
        assert_eq!(expense_ratio(json), (Some(0.0022), ExpenseRatioRead::Found));
    }

    #[test]
    fn falls_back_to_key_statistics() {
        let json = r#"{"quoteSummary":{"result":[{
            "fundProfile":{"feesExpensesInvestment":{"annualReportExpenseRatio":{}}},
            "defaultKeyStatistics":{"annualReportExpenseRatio":{"raw":0.0007,"fmt":"0.07%"}}
        }],"error":null}}"#;
        assert_eq!(expense_ratio(json), (Some(0.0007), ExpenseRatioRead::Found));
    }

    #[test]
    fn nothing_when_missing_or_out_of_range() {
        let none = (None, ExpenseRatioRead::NotFound);
        assert_eq!(
            expense_ratio(r#"{"quoteSummary":{"result":[{}],"error":null}}"#),
            none
        );
        assert_eq!(
            expense_ratio(
                r#"{"quoteSummary":{"result":null,"error":{"code":"Not Found","description":"x"}}}"#
            ),
            none
        );
        let percent_unit = r#"{"quoteSummary":{"result":[{
            "defaultKeyStatistics":{"annualReportExpenseRatio":{"raw":0.22}}
        }]}}"#;
        assert_eq!(expense_ratio(percent_unit), none);
    }

    #[test]
    fn an_unreadable_answer_or_a_refused_request_is_a_failure_not_no_ratio() {
        assert_eq!(expense_ratio("not json"), (None, ExpenseRatioRead::Failed));
        assert_eq!(
            expense_ratio("<html>Too Many Requests</html>"),
            (None, ExpenseRatioRead::Failed)
        );
        assert_eq!(outcome_of_status(429), ExpenseRatioRead::Failed);
        assert_eq!(outcome_of_status(500), ExpenseRatioRead::Failed);
        assert_eq!(outcome_of_status(401), ExpenseRatioRead::Failed);
        assert_eq!(outcome_of_status(404), ExpenseRatioRead::NotFound);
    }
}
