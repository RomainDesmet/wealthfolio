//! Envelope tools: read each account's French envelope (PEA, assurance-vie,
//! livrets...) with its seniority, fees and how full its ceiling is, and
//! preview then save one reviewed change to an account's envelope facts.
//!
//! Figures are informative, computed from the data the app holds; nothing
//! here is advice.

use std::sync::Arc;

use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::json;
use wealthfolio_core::envelopes::{
    AccountEnvelopeOverview, CeilingBasis, CeilingNote, DepositsBaseline, EnvelopeFacts,
    EnvelopeFees, EnvelopeRuleKind, EnvelopeType, SharedCeiling, SuggestionConfidence,
};

use crate::env::AgentEnvironment;
use crate::scope::AgentScope;
use crate::tool::{AgentTool, AgentToolAccess, AgentToolError, AgentToolResult};

/// A field that is either left out (keep the stored value) or sent, possibly
/// as null (clear it).
fn present<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

fn failed(error: impl std::fmt::Display) -> AgentToolError {
    AgentToolError::ExecutionFailed(error.to_string())
}

const ADVICE_NOTE: &str = "Informative figures computed from the activities and valuations recorded in the app, with the rules dated in Settings > Envelopes. They are not tax or investment advice.";

// --- Read --------------------------------------------------------------------

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GetAccountEnvelopesArgs {
    #[serde(default)]
    pub account_id: Option<String>,
    /// Also list hidden (inactive) accounts, as get_accounts does.
    #[serde(default)]
    pub include_hidden: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeniorityDto {
    pub since: NaiveDate,
    pub years: u32,
    pub months: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub milestone_years: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub milestone_date: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub milestone_reached: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CeilingDto {
    pub kind: EnvelopeRuleKind,
    pub basis: CeilingBasis,
    pub ceiling: Decimal,
    pub currency: String,
    /// Null when it cannot be measured (see notes).
    pub used: Option<Decimal>,
    /// For a PEA with its holder's PEA-PME: the smaller room of the PEA's
    /// own ceiling and of the shared one.
    pub remaining: Option<Decimal>,
    pub percent_used: Option<Decimal>,
    /// A balance ceiling: the day of the balance read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valued_on: Option<NaiveDate>,
    /// A PEA with its holder's PEA-PME: the PEA + PEA-PME ceiling.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shared_ceiling: Option<SharedCeiling>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counted_from: Option<NaiveDate>,
    pub deposit_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub baseline_amount: Option<Decimal>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shared_with_account_ids: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<CeilingNote>,
    pub rule_effective_from: NaiveDate,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule_source_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionDto {
    pub envelope_type: EnvelopeType,
    pub confidence: SuggestionConfidence,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountEnvelopeDto {
    pub account_id: String,
    pub account_name: String,
    pub account_type: String,
    pub currency: String,
    pub hidden: bool,
    /// The confirmed envelope facts; null when none is set yet.
    pub envelope: Option<EnvelopeFacts>,
    /// A guess from the account's name or type, for an account without an
    /// envelope. Never stored until the user confirms it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<SuggestionDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seniority: Option<SeniorityDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ceiling: Option<CeilingDto>,
}

impl From<AccountEnvelopeOverview> for AccountEnvelopeDto {
    fn from(overview: AccountEnvelopeOverview) -> Self {
        let seniority = overview.seniority.map(|s| SeniorityDto {
            since: s.since,
            years: s.years,
            months: s.months,
            milestone_years: s.milestone.as_ref().map(|m| m.years),
            milestone_date: s.milestone.as_ref().map(|m| m.date),
            milestone_reached: s.milestone.as_ref().map(|m| m.reached),
        });
        let ceiling = overview.fill.map(|fill| CeilingDto {
            percent_used: fill.used.and_then(|used| {
                (!fill.ceiling.is_zero())
                    .then(|| (used / fill.ceiling * Decimal::from(100)).round_dp(1))
            }),
            used: fill.used.map(|used| used.round_dp(2)),
            remaining: fill.remaining.map(|remaining| remaining.round_dp(2)),
            valued_on: fill.valued_on,
            shared_ceiling: fill.shared_ceiling,
            kind: fill.kind,
            basis: fill.basis,
            ceiling: fill.ceiling,
            currency: fill.currency,
            counted_from: fill.counted_from,
            deposit_count: fill.deposit_count,
            baseline_amount: fill.baseline_amount,
            shared_with_account_ids: fill.shared_with_account_ids,
            notes: fill.notes,
            rule_effective_from: fill.rule_effective_from,
            rule_source_url: fill.rule_source_url,
        });
        Self {
            account_id: overview.account.id,
            account_name: overview.account.name,
            account_type: overview.account.account_type,
            currency: overview.account.currency,
            hidden: !overview.account.is_active,
            envelope: overview.envelope.map(|envelope| envelope.facts),
            suggestion: overview.suggestion.map(|s| SuggestionDto {
                envelope_type: s.envelope_type,
                confidence: s.confidence,
            }),
            seniority,
            ceiling,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GetAccountEnvelopesOutput {
    pub accounts: Vec<AccountEnvelopeDto>,
    pub count: usize,
    pub note: &'static str,
}

/// Lists accounts with their envelope facts, seniority and ceiling fill.
pub struct GetAccountEnvelopes;

#[async_trait::async_trait]
impl AgentTool for GetAccountEnvelopes {
    fn name(&self) -> &'static str {
        "get_account_envelopes"
    }

    fn description(&self) -> &'static str {
        "List the user's accounts with their French envelope (PEA, PEA-PME, assurance-vie, PER, CTO, Livret A, LDDS, LEP, Livret Jeune, CEL, PEL, compte courant, compte a terme, crypto wallet or platform, other): opening date, seniority (whole years and months, and the date of the 5-year PEA or 8-year assurance-vie milestone), envelope fees (management, versement, custody and arbitrage fees, in % or in the account currency), and how full the envelope's ceiling is in euros (cumulative versements for PEA and PEL, PEA with PEA-PME combined per holder, balance for livrets and CEL with its date). Accounts without a confirmed envelope carry a suggestion only. Hidden accounts are left out unless includeHidden is true; accountId returns that account even when hidden. Figures are informative, from the app's data."
    }

    fn input_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "accountId": { "type": "string", "description": "Only this account (id from get_accounts)." },
                "includeHidden": { "type": "boolean", "description": "Also list hidden accounts (isActive false). Default false." }
            }
        })
    }

    fn required_scopes(&self) -> &'static [AgentScope] {
        &[AgentScope::AccountsRead]
    }

    fn access_level(&self) -> AgentToolAccess {
        AgentToolAccess::Read
    }

    async fn call(
        &self,
        env: Arc<dyn AgentEnvironment>,
        args: serde_json::Value,
    ) -> Result<AgentToolResult, AgentToolError> {
        let args: GetAccountEnvelopesArgs = serde_json::from_value(args)?;
        let service = env.envelope_service();
        let overviews = match args.account_id.as_deref().map(str::trim) {
            Some(id) if !id.is_empty() => vec![service
                .get_account_overview(id)
                .map_err(|e| AgentToolError::InvalidInput(e.to_string()))?],
            _ => service
                .get_overviews()
                .map_err(failed)?
                .into_iter()
                .filter(|overview| args.include_hidden || overview.account.is_active)
                .collect(),
        };
        let accounts: Vec<AccountEnvelopeDto> = overviews.into_iter().map(Into::into).collect();
        Ok(AgentToolResult {
            content: serde_json::to_value(GetAccountEnvelopesOutput {
                count: accounts.len(),
                accounts,
                note: ADVICE_NOTE,
            })?,
        })
    }
}

// --- Prepare and commit ------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BaselineArg {
    pub amount: Decimal,
    pub as_of: NaiveDate,
}

/// One change to an account's envelope. Fields left out keep their stored
/// values; null clears them. `remove` takes the envelope off the account.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnvelopeChangeArgs {
    pub account_id: String,
    #[serde(default)]
    pub envelope_type: Option<EnvelopeType>,
    #[serde(default, deserialize_with = "present")]
    pub opening_date: Option<Option<NaiveDate>>,
    #[serde(default, deserialize_with = "present")]
    pub first_deposit_date: Option<Option<NaiveDate>>,
    #[serde(default, deserialize_with = "present")]
    pub holder: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub management_fee_pct: Option<Option<Decimal>>,
    #[serde(default, deserialize_with = "present")]
    pub deposit_fee_pct: Option<Option<Decimal>>,
    #[serde(default, deserialize_with = "present")]
    pub custody_fee_pct: Option<Option<Decimal>>,
    #[serde(default, deserialize_with = "present")]
    pub custody_fee_amount: Option<Option<Decimal>>,
    #[serde(default, deserialize_with = "present")]
    pub arbitration_fee_pct: Option<Option<Decimal>>,
    #[serde(default, deserialize_with = "present")]
    pub arbitration_fee_amount: Option<Option<Decimal>>,
    #[serde(default, deserialize_with = "present")]
    pub deposits_baseline: Option<Option<BaselineArg>>,
    #[serde(default)]
    pub remove: bool,
}

/// The reviewed change, passed back unchanged to the commit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReviewedEnvelopeChange {
    pub account_id: String,
    /// The envelope stored when the change was prepared; null: none.
    pub expected: Option<EnvelopeFacts>,
    /// The envelope to store; null removes it.
    pub proposed: Option<EnvelopeFacts>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldChange {
    pub field: &'static str,
    pub from: serde_json::Value,
    pub to: serde_json::Value,
}

fn pick<T: Clone>(arg: &Option<Option<T>>, stored: Option<T>) -> Option<T> {
    match arg {
        Some(value) => value.clone(),
        None => stored,
    }
}

/// The proposed facts, from the stored ones and the arguments.
fn proposed_facts(
    args: &EnvelopeChangeArgs,
    stored: Option<&EnvelopeFacts>,
    errors: &mut Vec<String>,
) -> Option<EnvelopeFacts> {
    if args.remove {
        return None;
    }
    let envelope_type = match (args.envelope_type, stored) {
        (Some(envelope_type), _) => envelope_type,
        (None, Some(stored)) => stored.envelope_type,
        (None, None) => {
            errors.push(
                "envelopeType is required for an account that has no envelope yet".to_string(),
            );
            return None;
        }
    };
    let base = stored
        .cloned()
        .unwrap_or_else(|| EnvelopeFacts::new(envelope_type));
    let fees = EnvelopeFees {
        management_fee_pct: pick(&args.management_fee_pct, base.fees.management_fee_pct),
        deposit_fee_pct: pick(&args.deposit_fee_pct, base.fees.deposit_fee_pct),
        custody_fee_pct: pick(&args.custody_fee_pct, base.fees.custody_fee_pct),
        custody_fee_amount: pick(&args.custody_fee_amount, base.fees.custody_fee_amount),
        arbitration_fee_pct: pick(&args.arbitration_fee_pct, base.fees.arbitration_fee_pct),
        arbitration_fee_amount: pick(
            &args.arbitration_fee_amount,
            base.fees.arbitration_fee_amount,
        ),
    };
    let deposits_baseline = match &args.deposits_baseline {
        Some(Some(baseline)) => Some(DepositsBaseline {
            amount: baseline.amount,
            as_of: baseline.as_of,
        }),
        Some(None) => None,
        None => base.deposits_baseline.clone(),
    };
    Some(
        EnvelopeFacts {
            envelope_type,
            opening_date: pick(&args.opening_date, base.opening_date),
            first_deposit_date: pick(&args.first_deposit_date, base.first_deposit_date),
            holder: pick(&args.holder, base.holder.clone()),
            fees,
            deposits_baseline,
        }
        .normalized(),
    )
}

fn field_changes(from: Option<&EnvelopeFacts>, to: Option<&EnvelopeFacts>) -> Vec<FieldChange> {
    let value = |facts: Option<&EnvelopeFacts>| {
        facts
            .and_then(|facts| serde_json::to_value(facts).ok())
            .unwrap_or(serde_json::Value::Null)
    };
    let (before, after) = (value(from), value(to));
    let fields: [(&'static str, &[&str]); 11] = [
        ("envelopeType", &["envelopeType"]),
        ("openingDate", &["openingDate"]),
        ("firstDepositDate", &["firstDepositDate"]),
        ("holder", &["holder"]),
        ("managementFeePct", &["fees", "managementFeePct"]),
        ("depositFeePct", &["fees", "depositFeePct"]),
        ("custodyFeePct", &["fees", "custodyFeePct"]),
        ("custodyFeeAmount", &["fees", "custodyFeeAmount"]),
        ("arbitrationFeePct", &["fees", "arbitrationFeePct"]),
        ("arbitrationFeeAmount", &["fees", "arbitrationFeeAmount"]),
        ("depositsBaseline", &["depositsBaseline"]),
    ];
    let at = |root: &serde_json::Value, path: &[&str]| {
        path.iter()
            .try_fold(root, |value, key| value.get(*key))
            .cloned()
            .unwrap_or(serde_json::Value::Null)
    };
    fields
        .iter()
        .map(|(field, path)| FieldChange {
            field,
            from: at(&before, path),
            to: at(&after, path),
        })
        .filter(|change| change.from != change.to)
        .collect()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrepareEnvelopeChangeOutput {
    /// True when the commit would save this change.
    pub ready: bool,
    pub account_name: Option<String>,
    pub change: ReviewedEnvelopeChange,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<FieldChange>,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}

async fn prepare(
    env: &dyn AgentEnvironment,
    args: EnvelopeChangeArgs,
) -> Result<PrepareEnvelopeChangeOutput, AgentToolError> {
    let service = env.envelope_service();
    let account_id = args.account_id.trim().to_string();
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let overview = match service.get_account_overview(&account_id) {
        Ok(overview) => Some(overview),
        Err(error) => {
            errors.push(format!(
                "{error}. get_account_envelopes lists the accounts that can hold an envelope"
            ));
            None
        }
    };
    let stored = overview
        .as_ref()
        .and_then(|o| o.envelope.as_ref())
        .map(|e| e.facts.clone());
    let proposed = if overview.is_some() {
        proposed_facts(&args, stored.as_ref(), &mut errors)
    } else {
        None
    };
    if let Some(facts) = &proposed {
        if let Err(error) = facts.validate(service.today()) {
            errors.push(error.to_string());
        }
        if facts.opening_date.is_none() {
            warnings.push(
                "Without an opening date, seniority is unknown and every recorded versement counts against the ceiling.".to_string(),
            );
        }
    }
    if args.remove && stored.is_none() && overview.is_some() {
        warnings.push("The account has no envelope; nothing to remove.".to_string());
    }
    let changes = field_changes(stored.as_ref(), proposed.as_ref());
    let ready = errors.is_empty() && (stored != proposed);
    Ok(PrepareEnvelopeChangeOutput {
        ready,
        account_name: overview.map(|o| o.account.name),
        change: ReviewedEnvelopeChange {
            account_id,
            expected: stored,
            proposed,
        },
        changes,
        warnings,
        errors,
    })
}

fn change_schema() -> serde_json::Value {
    let rate = |what: &str| json!({ "type": ["number", "null"], "minimum": 0, "maximum": 100, "description": format!("{what}, in percent (0.6 = 0.6 %); null clears it.") });
    let amount = |what: &str| json!({ "type": ["number", "null"], "minimum": 0, "description": format!("{what}, in the account's currency; null clears it.") });
    let types: Vec<&str> = EnvelopeType::ALL.iter().map(|t| t.as_str()).collect();
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["accountId"],
        "properties": {
            "accountId": { "type": "string", "description": "Id of the account, from get_account_envelopes." },
            "envelopeType": { "type": "string", "enum": types, "description": "Required when the account has no envelope yet." },
            "openingDate": { "type": ["string", "null"], "format": "date", "description": "Date d'ouverture, YYYY-MM-DD; drives the PEA 5-year and assurance-vie 8-year seniority." },
            "firstDepositDate": { "type": ["string", "null"], "format": "date", "description": "Assurance-vie only: date of the first versement when it differs from the opening date." },
            "holder": { "type": ["string", "null"], "description": "Titulaire. PEA and PEA-PME of the same holder share the 225 000 EUR ceiling; leave out when all accounts are one person's." },
            "managementFeePct": rate("Frais de gestion per year"),
            "depositFeePct": rate("Frais sur versement"),
            "custodyFeePct": rate("Droits de garde per year"),
            "custodyFeeAmount": amount("Droits de garde per year"),
            "arbitrationFeePct": rate("Frais d'arbitrage"),
            "arbitrationFeeAmount": amount("Frais d'arbitrage per arbitrage"),
            "depositsBaseline": {
                "type": ["object", "null"],
                "additionalProperties": false,
                "required": ["amount", "asOf"],
                "properties": {
                    "amount": { "type": "number", "minimum": 0, "description": "Cumulative versements in euros up to and including asOf." },
                    "asOf": { "type": "string", "format": "date" }
                },
                "description": "Versements made before the history the app holds (plan transferred from another bank, history imported late). Recorded versements after asOf are added to it."
            },
            "remove": { "type": "boolean", "description": "Take the envelope off the account." }
        }
    })
}

/// Preview one change to an account's envelope without saving it.
pub struct PrepareAccountEnvelopeChange;

#[async_trait::async_trait]
impl AgentTool for PrepareAccountEnvelopeChange {
    fn name(&self) -> &'static str {
        "prepare_account_envelope_change"
    }

    fn description(&self) -> &'static str {
        "Preview setting, editing or removing an account's French envelope WITHOUT saving: envelope type, opening date, first versement date (assurance-vie), holder, envelope fees and a versements baseline. Fields left out keep their stored values; null clears them. Returns the stored and proposed facts as change.expected and change.proposed, the changed fields, warnings and errors. Show the preview to the user, then pass change unchanged to commit_account_envelope_change."
    }

    fn input_schema(&self) -> serde_json::Value {
        change_schema()
    }

    fn required_scopes(&self) -> &'static [AgentScope] {
        &[AgentScope::AccountsRead, AgentScope::AccountsWrite]
    }

    fn access_level(&self) -> AgentToolAccess {
        AgentToolAccess::Draft
    }

    async fn call(
        &self,
        env: Arc<dyn AgentEnvironment>,
        args: serde_json::Value,
    ) -> Result<AgentToolResult, AgentToolError> {
        let args: EnvelopeChangeArgs = serde_json::from_value(args)?;
        let output = prepare(env.as_ref(), args).await?;
        Ok(AgentToolResult {
            content: serde_json::to_value(output)?,
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommitEnvelopeChangeArgs {
    pub change: ReviewedEnvelopeChange,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitEnvelopeChangeOutput {
    pub committed: bool,
    pub account: AccountEnvelopeDto,
    pub message: &'static str,
}

/// Save one reviewed envelope change.
pub struct CommitAccountEnvelopeChange;

#[async_trait::async_trait]
impl AgentTool for CommitAccountEnvelopeChange {
    fn name(&self) -> &'static str {
        "commit_account_envelope_change"
    }

    fn description(&self) -> &'static str {
        "MUTATES data. Save the change returned by prepare_account_envelope_change: pass its change object unchanged, after the user's confirmation. The facts are checked again, and the change is rejected if the account's envelope changed since review (prepare it again then). Changes only the account's envelope facts, never its activities or other settings. Returns the account with its envelope, seniority and ceiling."
    }

    fn input_schema(&self) -> serde_json::Value {
        let facts = json!({ "type": ["object", "null"], "description": "From prepare_account_envelope_change, unchanged." });
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["change"],
            "properties": {
                "change": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["accountId", "expected", "proposed"],
                    "properties": {
                        "accountId": { "type": "string" },
                        "expected": facts.clone(),
                        "proposed": facts
                    }
                }
            }
        })
    }

    fn required_scopes(&self) -> &'static [AgentScope] {
        &[AgentScope::AccountsRead, AgentScope::AccountsWrite]
    }

    fn access_level(&self) -> AgentToolAccess {
        AgentToolAccess::Write
    }

    async fn call(
        &self,
        env: Arc<dyn AgentEnvironment>,
        args: serde_json::Value,
    ) -> Result<AgentToolResult, AgentToolError> {
        let CommitEnvelopeChangeArgs { change } = serde_json::from_value(args)?;
        let service = env.envelope_service();
        let overview = service
            .save_envelope_reviewed(&change.account_id, change.expected, change.proposed)
            .await
            .map_err(|e| AgentToolError::InvalidInput(e.to_string()))?;
        Ok(AgentToolResult {
            content: serde_json::to_value(CommitEnvelopeChangeOutput {
                committed: true,
                account: overview.into(),
                message: "Envelope saved.",
            })?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use wealthfolio_core::envelopes::{
        AccountEnvelope, AccountEnvelopeOverview, EnvelopeAccountSummary, EnvelopeRule,
        EnvelopeRuleSet, EnvelopeServiceTrait,
    };

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    /// One account, "pea", whose envelope is kept in memory.
    #[derive(Default)]
    struct FakeEnvelopes {
        stored: Mutex<Option<EnvelopeFacts>>,
        hidden: bool,
    }

    impl FakeEnvelopes {
        fn overview(&self) -> AccountEnvelopeOverview {
            AccountEnvelopeOverview {
                account: EnvelopeAccountSummary {
                    id: "pea".into(),
                    name: "Mon PEA".into(),
                    account_type: "SECURITIES".into(),
                    currency: "EUR".into(),
                    group: None,
                    is_active: !self.hidden,
                },
                envelope: self
                    .stored
                    .lock()
                    .unwrap()
                    .clone()
                    .map(|facts| AccountEnvelope {
                        account_id: "pea".into(),
                        facts,
                        created_at: chrono::Utc::now().naive_utc(),
                        updated_at: chrono::Utc::now().naive_utc(),
                    }),
                suggestion: None,
                seniority: None,
                fill: None,
            }
        }
    }

    #[async_trait::async_trait]
    impl EnvelopeServiceTrait for FakeEnvelopes {
        fn get_overviews(&self) -> wealthfolio_core::Result<Vec<AccountEnvelopeOverview>> {
            Ok(vec![self.overview()])
        }
        fn get_account_overview(
            &self,
            id: &str,
        ) -> wealthfolio_core::Result<AccountEnvelopeOverview> {
            if id == "pea" {
                Ok(self.overview())
            } else {
                Err(wealthfolio_core::Error::Unexpected(format!(
                    "No account {id}"
                )))
            }
        }
        async fn save_envelope(
            &self,
            _: &str,
            facts: EnvelopeFacts,
        ) -> wealthfolio_core::Result<AccountEnvelopeOverview> {
            *self.stored.lock().unwrap() = Some(facts);
            Ok(self.overview())
        }
        async fn delete_envelope(&self, _: &str) -> wealthfolio_core::Result<()> {
            *self.stored.lock().unwrap() = None;
            Ok(())
        }
        async fn save_envelope_reviewed(
            &self,
            _: &str,
            expected: Option<EnvelopeFacts>,
            proposed: Option<EnvelopeFacts>,
        ) -> wealthfolio_core::Result<AccountEnvelopeOverview> {
            let mut stored = self.stored.lock().unwrap();
            if *stored != expected {
                return Err(wealthfolio_core::Error::Unexpected(
                    "changed since review".into(),
                ));
            }
            *stored = proposed;
            drop(stored);
            Ok(self.overview())
        }
        fn get_rules(&self) -> wealthfolio_core::Result<Vec<EnvelopeRule>> {
            Ok(Vec::new())
        }
        async fn save_rule_set(
            &self,
            _: EnvelopeRuleSet,
        ) -> wealthfolio_core::Result<Vec<EnvelopeRule>> {
            Ok(Vec::new())
        }
        async fn delete_rule_set(
            &self,
            _: NaiveDate,
        ) -> wealthfolio_core::Result<Vec<EnvelopeRule>> {
            Ok(Vec::new())
        }
        fn today(&self) -> NaiveDate {
            day(2026, 12, 19)
        }
    }

    struct Env(Arc<FakeEnvelopes>);

    #[async_trait::async_trait]
    impl AgentEnvironment for Env {
        fn base_currency(&self) -> String {
            "EUR".to_string()
        }
        fn envelope_service(&self) -> Arc<dyn EnvelopeServiceTrait> {
            self.0.clone()
        }
        crate::tools::test_support::unreachable_services!(@each
            account_service: dyn wealthfolio_core::accounts::AccountServiceTrait,
            activity_service: dyn wealthfolio_core::activities::ActivityServiceTrait,
            holdings_service: dyn wealthfolio_core::portfolio::holdings::HoldingsServiceTrait,
            valuation_service: dyn wealthfolio_core::portfolio::valuation::ValuationServiceTrait,
            goal_service: dyn wealthfolio_core::goals::GoalServiceTrait,
            settings_service: dyn wealthfolio_core::settings::SettingsServiceTrait,
            quote_service: dyn wealthfolio_core::quotes::QuoteServiceTrait,
            asset_service: dyn wealthfolio_core::assets::AssetServiceTrait,
            allocation_service: dyn wealthfolio_core::portfolio::allocation::AllocationServiceTrait,
            performance_service: dyn wealthfolio_core::portfolio::performance::PerformanceServiceTrait,
            income_service: dyn wealthfolio_core::portfolio::income::IncomeServiceTrait,
            health_service: dyn wealthfolio_core::health::HealthServiceTrait,
            taxonomy_service: dyn wealthfolio_core::taxonomies::TaxonomyServiceTrait,
            portfolio_service: dyn wealthfolio_core::portfolios::PortfolioServiceTrait,
            net_worth_service: dyn wealthfolio_core::portfolio::net_worth::NetWorthServiceTrait,
            cash_activity_service: dyn wealthfolio_spending::cash_activities::CashActivityServiceTrait,
            categorization_rules_service: dyn wealthfolio_spending::categorization_rules::CategorizationRulesServiceTrait,
            budget_service: dyn wealthfolio_spending::budget::BudgetServiceTrait,
            spending_events_service: dyn wealthfolio_spending::events::EventsServiceTrait,
            spending_analytics_service: dyn wealthfolio_spending::analytics::AnalyticsServiceTrait,
            spending_insight_service: dyn wealthfolio_spending::insight::InsightServiceTrait,
            spending_settings_service: wealthfolio_spending::settings::SpendingSettingsService,
        );
    }

    fn env() -> (Arc<FakeEnvelopes>, Arc<dyn AgentEnvironment>) {
        let fake = Arc::new(FakeEnvelopes::default());
        (fake.clone(), Arc::new(Env(fake)))
    }

    #[tokio::test]
    async fn prepare_then_commit_sets_an_envelope() {
        let (fake, env) = env();
        let prepared = PrepareAccountEnvelopeChange
            .call(
                env.clone(),
                json!({"accountId":"pea","envelopeType":"PEA","openingDate":"2019-03-12","managementFeePct":0.5}),
            )
            .await
            .unwrap()
            .content;
        assert_eq!(prepared["ready"], true);
        assert_eq!(prepared["change"]["expected"], serde_json::Value::Null);
        assert_eq!(prepared["change"]["proposed"]["envelopeType"], "PEA");
        assert!(prepared["changes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["field"] == "managementFeePct"));
        assert!(
            fake.stored.lock().unwrap().is_none(),
            "prepare saves nothing"
        );

        let committed = CommitAccountEnvelopeChange
            .call(env.clone(), json!({"change": prepared["change"].clone()}))
            .await
            .unwrap()
            .content;
        assert_eq!(committed["committed"], true);
        let stored = fake.stored.lock().unwrap().clone().unwrap();
        assert_eq!(stored.opening_date, Some(day(2019, 3, 12)));
        assert_eq!(stored.fees.management_fee_pct, Some(Decimal::new(5, 1)));

        // The same reviewed change again is stale now.
        let stale = CommitAccountEnvelopeChange
            .call(env, json!({"change": prepared["change"].clone()}))
            .await;
        assert!(stale.is_err());
    }

    #[tokio::test]
    async fn left_out_fields_keep_stored_values_and_null_clears_them() {
        let (fake, env) = env();
        let mut facts = EnvelopeFacts::new(EnvelopeType::AssuranceVie);
        facts.opening_date = Some(day(2015, 1, 1));
        facts.fees.management_fee_pct = Some(Decimal::new(6, 1));
        *fake.stored.lock().unwrap() = Some(facts);
        let prepared = PrepareAccountEnvelopeChange
            .call(
                env,
                json!({"accountId":"pea","managementFeePct":null,"holder":" Moi "}),
            )
            .await
            .unwrap()
            .content;
        let proposed = &prepared["change"]["proposed"];
        assert_eq!(proposed["envelopeType"], "ASSURANCE_VIE");
        assert_eq!(proposed["openingDate"], "2015-01-01");
        assert_eq!(
            proposed["fees"]["managementFeePct"],
            serde_json::Value::Null
        );
        assert_eq!(proposed["holder"], "Moi");
    }

    #[tokio::test]
    async fn prepare_reports_errors_instead_of_saving() {
        let (_, env) = env();
        let missing_type = PrepareAccountEnvelopeChange
            .call(
                env.clone(),
                json!({"accountId":"pea","openingDate":"2020-01-01"}),
            )
            .await
            .unwrap()
            .content;
        assert_eq!(missing_type["ready"], false);
        let future = PrepareAccountEnvelopeChange
            .call(
                env.clone(),
                json!({"accountId":"pea","envelopeType":"PEA","openingDate":"2030-01-01"}),
            )
            .await
            .unwrap()
            .content;
        assert_eq!(future["ready"], false);
        let unknown = PrepareAccountEnvelopeChange
            .call(env, json!({"accountId":"nope","envelopeType":"PEA"}))
            .await
            .unwrap()
            .content;
        assert_eq!(unknown["ready"], false);
        assert!(unknown["errors"][0]
            .as_str()
            .unwrap()
            .contains("get_account_envelopes"));
    }

    #[tokio::test]
    async fn read_tool_lists_accounts_with_the_informative_note() {
        let (_, env) = env();
        let read = GetAccountEnvelopes
            .call(env, json!({}))
            .await
            .unwrap()
            .content;
        assert_eq!(read["count"], 1);
        assert_eq!(read["accounts"][0]["accountName"], "Mon PEA");
        assert!(read["note"].as_str().unwrap().contains("not tax"));
    }

    #[tokio::test]
    async fn read_tool_leaves_hidden_accounts_out_unless_asked() {
        let env: Arc<dyn AgentEnvironment> = Arc::new(Env(Arc::new(FakeEnvelopes {
            hidden: true,
            ..FakeEnvelopes::default()
        })));
        let count = |args: serde_json::Value| {
            let env = env.clone();
            async move { GetAccountEnvelopes.call(env, args).await.unwrap().content["count"].clone() }
        };
        assert_eq!(count(json!({})).await, 0);
        assert_eq!(count(json!({"includeHidden": true})).await, 1);
        assert_eq!(count(json!({"accountId": "pea"})).await, 1);
    }

    #[test]
    fn scopes_reuse_the_account_scopes() {
        assert_eq!(
            GetAccountEnvelopes.required_scopes(),
            &[AgentScope::AccountsRead]
        );
        assert_eq!(
            CommitAccountEnvelopeChange.required_scopes(),
            &[AgentScope::AccountsRead, AgentScope::AccountsWrite]
        );
        assert_eq!(
            PrepareAccountEnvelopeChange.access_level(),
            AgentToolAccess::Draft
        );
    }
}
