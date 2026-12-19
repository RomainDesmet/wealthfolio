//! Goals, envelopes, portfolios, categories and classifications.

use super::*;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CategoryRow {
    taxonomy_id: String,
    taxonomy: String,
    id: String,
    name: String,
    key: String,
    parent_id: Option<String>,
    parent: Option<String>,
    color: String,
    description: Option<String>,
    sort_order: i32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ClassificationRow {
    asset_id: String,
    symbol: Option<String>,
    asset_name: Option<String>,
    taxonomy: Option<String>,
    category: Option<String>,
    category_key: Option<String>,
    category_id: String,
    weight: i32,
    source: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LinkedAccount {
    account_id: String,
    account_name: Option<String>,
    share_percent: f64,
    tax_bucket: Option<String>,
}

/// Goal columns that are forecasts; goals export their projection themselves.
const GOAL_FORECAST_COLUMNS: [&str; 2] = ["projectedCompletionDate", "projectedValueAtTargetDate"];

/// One account's envelope, as the Enveloppes settings page shows it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EnvelopeRow {
    account_id: String,
    account_name: String,
    envelope_type: String,
    opening_date: Option<NaiveDate>,
    first_deposit_date: Option<NaiveDate>,
    holder: Option<String>,
    seniority_years: Option<u32>,
    seniority_months: Option<u32>,
    milestone_years: Option<u32>,
    milestone_date: Option<NaiveDate>,
    management_fee_pct: Option<Decimal>,
    deposit_fee_pct: Option<Decimal>,
    custody_fee_pct: Option<Decimal>,
    custody_fee_amount: Option<Decimal>,
    arbitration_fee_pct: Option<Decimal>,
    arbitration_fee_amount: Option<Decimal>,
    fee_currency: String,
    deposits_baseline_amount: Option<Decimal>,
    deposits_baseline_as_of: Option<NaiveDate>,
    ceiling_kind: Option<String>,
    ceiling: Option<Decimal>,
    ceiling_used: Option<Decimal>,
    ceiling_remaining: Option<Decimal>,
    ceiling_percent_used: Option<Decimal>,
    ceiling_currency: Option<String>,
}

fn envelope_row(overview: &AccountEnvelopeOverview) -> Option<EnvelopeRow> {
    let envelope = overview.envelope.as_ref()?;
    let facts = &envelope.facts;
    let fill = overview.fill.as_ref();
    let milestone = overview
        .seniority
        .as_ref()
        .and_then(|seniority| seniority.milestone.as_ref());
    Some(EnvelopeRow {
        account_id: overview.account.id.clone(),
        account_name: overview.account.name.clone(),
        envelope_type: facts.envelope_type.as_str().to_string(),
        opening_date: facts.opening_date,
        first_deposit_date: facts.first_deposit_date,
        holder: facts.holder.clone(),
        seniority_years: overview.seniority.as_ref().map(|s| s.years),
        seniority_months: overview.seniority.as_ref().map(|s| s.months),
        milestone_years: milestone.map(|m| m.years),
        milestone_date: milestone.map(|m| m.date),
        management_fee_pct: facts.fees.management_fee_pct,
        deposit_fee_pct: facts.fees.deposit_fee_pct,
        custody_fee_pct: facts.fees.custody_fee_pct,
        custody_fee_amount: facts.fees.custody_fee_amount,
        arbitration_fee_pct: facts.fees.arbitration_fee_pct,
        arbitration_fee_amount: facts.fees.arbitration_fee_amount,
        fee_currency: overview.account.currency.clone(),
        deposits_baseline_amount: facts.deposits_baseline.as_ref().map(|b| b.amount),
        deposits_baseline_as_of: facts.deposits_baseline.as_ref().map(|b| b.as_of),
        ceiling_kind: fill.map(|fill| fill.kind.as_str().to_string()),
        ceiling: fill.map(|fill| fill.ceiling),
        ceiling_used: fill.and_then(|fill| fill.used.map(|used| used.round_dp(2))),
        ceiling_remaining: fill.and_then(|fill| fill.remaining.map(|r| r.round_dp(2))),
        ceiling_percent_used: fill.and_then(|fill| {
            let used = fill.used?;
            (!fill.ceiling.is_zero())
                .then(|| (used / fill.ceiling * Decimal::from(100)).round_dp(2))
        }),
        ceiling_currency: fill.map(|fill| fill.currency.clone()),
    })
}

fn asset_symbol_or_id(assets: &HashMap<String, Asset>, asset_id: &str) -> String {
    assets
        .get(asset_id)
        .and_then(asset_symbol)
        .unwrap_or_else(|| asset_id.to_string())
}

impl DataExportService {
    pub(super) fn goal_records(&self, lookups: &Lookups) -> Result<Vec<ExportRecord>> {
        let accounts = &lookups.account_names;
        let goals = self.sources.goals.get_goals()?;
        let mut records = Vec::with_capacity(goals.len());
        for goal in &goals {
            let mut record = ExportRecord::from_record(goal)?;
            for column in GOAL_FORECAST_COLUMNS {
                record.remove(column);
            }
            let plan = self.sources.goals.get_goal_plan(&goal.id)?;
            record.set("planKind", plan.as_ref().map(|plan| plan.plan_kind.clone()));
            record.set(
                "plannerMode",
                plan.as_ref().and_then(|plan| plan.planner_mode.clone()),
            );
            record.set(
                "planSettings",
                plan.as_ref()
                    .map(|plan| {
                        serde_json::from_str::<Value>(&plan.settings_json)
                            .unwrap_or_else(|_| Value::String(plan.settings_json.clone()))
                    })
                    .unwrap_or(Value::Null),
            );
            let linked = self
                .sources
                .goals
                .get_goal_funding(&goal.id)?
                .into_iter()
                .map(|rule| LinkedAccount {
                    account_name: accounts.get(&rule.account_id).cloned(),
                    account_id: rule.account_id,
                    share_percent: rule.share_percent,
                    tax_bucket: rule.tax_bucket,
                })
                .collect::<Vec<_>>();
            record.set(
                "linkedAccounts",
                serde_json::to_value(&linked).unwrap_or(Value::Null),
            );
            records.push(record);
        }
        Ok(records)
    }

    pub(super) fn envelope_records(&self) -> Result<Vec<ExportRecord>> {
        let rows = self
            .sources
            .envelopes
            .get_overviews()?
            .iter()
            .filter_map(envelope_row)
            .collect::<Vec<_>>();
        ExportRecord::from_records(&rows)
    }

    pub(super) fn portfolio_records(&self, lookups: &Lookups) -> Result<Vec<ExportRecord>> {
        let accounts = &lookups.account_names;
        self.sources
            .portfolios
            .list_portfolios()?
            .iter()
            .map(|portfolio| {
                let names = portfolio
                    .account_ids
                    .iter()
                    .map(|id| accounts.get(id).cloned().unwrap_or_else(|| id.clone()))
                    .collect::<Vec<_>>();
                Ok(ExportRecord::from_record(portfolio)?.with("accountNames", names.join("; ")))
            })
            .collect()
    }

    pub(super) fn category_records(&self) -> Result<Vec<ExportRecord>> {
        let mut rows = Vec::new();
        for taxonomy in self.sources.taxonomies.get_taxonomies_with_categories()? {
            let names = taxonomy
                .categories
                .iter()
                .map(|category| (category.id.clone(), category.name.clone()))
                .collect::<HashMap<_, _>>();
            let mut categories = taxonomy.categories.clone();
            categories
                .sort_by(|a, b| (&a.parent_id, a.sort_order).cmp(&(&b.parent_id, b.sort_order)));
            for category in categories {
                rows.push(CategoryRow {
                    taxonomy_id: taxonomy.taxonomy.id.clone(),
                    taxonomy: taxonomy.taxonomy.name.clone(),
                    parent: category
                        .parent_id
                        .as_ref()
                        .and_then(|id| names.get(id).cloned()),
                    id: category.id,
                    name: category.name,
                    key: category.key,
                    parent_id: category.parent_id,
                    color: category.color,
                    description: category.description,
                    sort_order: category.sort_order,
                });
            }
        }
        ExportRecord::from_records(&rows)
    }

    pub(super) fn classification_records(&self, lookups: &Lookups) -> Result<Vec<ExportRecord>> {
        let assets = &lookups.assets;
        if assets.is_empty() {
            return Ok(Vec::new());
        }
        let mut taxonomy_names = HashMap::new();
        let mut categories = HashMap::new();
        for taxonomy in self.sources.taxonomies.get_taxonomies_with_categories()? {
            taxonomy_names.insert(taxonomy.taxonomy.id.clone(), taxonomy.taxonomy.name.clone());
            for category in taxonomy.categories {
                categories.insert(category.id.clone(), category);
            }
        }
        let asset_ids = assets.keys().cloned().collect::<Vec<_>>();
        let mut assignments = self
            .sources
            .taxonomies
            .get_asset_assignments_for_assets(&asset_ids)?;
        assignments.sort_by(|a, b| {
            (asset_symbol_or_id(assets, &a.asset_id), &a.taxonomy_id)
                .cmp(&(asset_symbol_or_id(assets, &b.asset_id), &b.taxonomy_id))
        });
        let rows = assignments
            .into_iter()
            .map(|assignment| {
                let asset = assets.get(&assignment.asset_id);
                let category = categories.get(&assignment.category_id);
                ClassificationRow {
                    symbol: asset.and_then(asset_symbol),
                    asset_name: asset.and_then(|asset| asset.name.clone()),
                    taxonomy: taxonomy_names.get(&assignment.taxonomy_id).cloned(),
                    category: category.map(|category| category.name.clone()),
                    category_key: category.map(|category| category.key.clone()),
                    asset_id: assignment.asset_id,
                    category_id: assignment.category_id,
                    weight: assignment.weight,
                    source: assignment.source,
                }
            })
            .collect::<Vec<_>>();
        ExportRecord::from_records(&rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelopes::{
        AccountEnvelope, CeilingBasis, CeilingFill, EnvelopeAccountSummary, EnvelopeFacts,
        EnvelopeRuleKind, EnvelopeType,
    };

    #[test]
    fn envelope_rows_carry_facts_and_the_share_of_the_ceiling_used() {
        let day = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        let mut facts = EnvelopeFacts::new(EnvelopeType::Pea);
        facts.opening_date = Some(day(2020, 3, 12));
        let overview = AccountEnvelopeOverview {
            account: EnvelopeAccountSummary {
                id: "pea".into(),
                name: "PEA".into(),
                account_type: "SECURITIES".into(),
                currency: "EUR".into(),
                group: None,
                is_active: true,
            },
            envelope: Some(AccountEnvelope {
                account_id: "pea".into(),
                facts,
                created_at: chrono::Utc::now().naive_utc(),
                updated_at: chrono::Utc::now().naive_utc(),
            }),
            suggestion: None,
            seniority: None,
            fill: Some(CeilingFill {
                kind: EnvelopeRuleKind::DepositCeiling,
                basis: CeilingBasis::Deposits,
                ceiling: Decimal::from(150_000),
                currency: "EUR".into(),
                used: Some(Decimal::from(93_000)),
                remaining: Some(Decimal::from(57_000)),
                valued_on: None,
                shared_ceiling: None,
                shared_with_account_ids: Vec::new(),
                counted_from: None,
                deposit_count: 4,
                baseline_amount: None,
                notes: Vec::new(),
                rule_effective_from: day(2026, 1, 1),
                rule_source_url: None,
            }),
        };
        let row = envelope_row(&overview).unwrap();
        assert_eq!(row.envelope_type, "PEA");
        assert_eq!(row.ceiling_percent_used, Some(Decimal::from(62)));
        assert_eq!(row.opening_date, Some(day(2020, 3, 12)));

        let none = AccountEnvelopeOverview {
            envelope: None,
            fill: None,
            ..overview
        };
        assert!(
            envelope_row(&none).is_none(),
            "accounts without an envelope are left out"
        );
    }
}
