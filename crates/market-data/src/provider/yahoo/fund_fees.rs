//! A fund's expense ratio (frais courants), from Yahoo's quoteSummary fund
//! modules. Asked separately from the profile, and only for ETFs and mutual
//! funds, so a module Yahoo lacks never costs the rest of the profile.

use serde::Deserialize;

use super::models::YahooPriceDetail;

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

/// The expense ratio as a fraction (`0.0022` is 0,22 %), from the fund
/// profile, else the key statistics. A figure outside 0 to 10 % reads as an
/// error of unit and is dropped.
pub(super) fn expense_ratio(response_text: &str) -> Option<f64> {
    let response: FundModulesResponse = serde_json::from_str(response_text).ok()?;
    let result = response.quote_summary.result?.into_iter().next()?;
    let from_profile = result
        .fund_profile
        .and_then(|p| p.fees_expenses_investment)
        .and_then(|f| f.annual_report_expense_ratio)
        .and_then(|d| d.raw);
    let from_statistics = result
        .default_key_statistics
        .and_then(|s| s.annual_report_expense_ratio)
        .and_then(|d| d.raw);
    from_profile
        .or(from_statistics)
        .filter(|ratio| ratio.is_finite() && *ratio >= 0.0 && *ratio <= 0.1)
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
        assert_eq!(expense_ratio(json), Some(0.0022));
    }

    #[test]
    fn falls_back_to_key_statistics() {
        let json = r#"{"quoteSummary":{"result":[{
            "fundProfile":{"feesExpensesInvestment":{"annualReportExpenseRatio":{}}},
            "defaultKeyStatistics":{"annualReportExpenseRatio":{"raw":0.0007,"fmt":"0.07%"}}
        }],"error":null}}"#;
        assert_eq!(expense_ratio(json), Some(0.0007));
    }

    #[test]
    fn nothing_when_missing_failed_or_out_of_range() {
        assert_eq!(
            expense_ratio(r#"{"quoteSummary":{"result":[{}],"error":null}}"#),
            None
        );
        assert_eq!(
            expense_ratio(
                r#"{"quoteSummary":{"result":null,"error":{"code":"Not Found","description":"x"}}}"#
            ),
            None
        );
        assert_eq!(expense_ratio("not json"), None);
        let percent_unit = r#"{"quoteSummary":{"result":[{
            "defaultKeyStatistics":{"annualReportExpenseRatio":{"raw":0.22}}
        }]}}"#;
        assert_eq!(expense_ratio(percent_unit), None);
    }
}
