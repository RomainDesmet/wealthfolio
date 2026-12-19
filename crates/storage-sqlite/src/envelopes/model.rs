//! Database rows for envelopes. Decimals are stored as text, dates as
//! `YYYY-MM-DD`.

use std::str::FromStr;

use chrono::{NaiveDate, NaiveDateTime};
use diesel::prelude::*;
use rust_decimal::Decimal;

use wealthfolio_core::envelopes::{
    AccountEnvelope, DepositsBaseline, EnvelopeFacts, EnvelopeFees, EnvelopeRule, EnvelopeRuleKind,
    EnvelopeType,
};
use wealthfolio_core::errors::{DatabaseError, Error, Result};

#[derive(Queryable, Selectable, Insertable, AsChangeset, Debug, Clone)]
#[diesel(table_name = crate::schema::account_envelopes)]
#[diesel(treat_none_as_null = true)]
pub struct AccountEnvelopeDB {
    pub account_id: String,
    pub envelope_type: String,
    pub opening_date: Option<String>,
    pub first_deposit_date: Option<String>,
    pub holder: Option<String>,
    pub management_fee_pct: Option<String>,
    pub deposit_fee_pct: Option<String>,
    pub custody_fee_pct: Option<String>,
    pub custody_fee_amount: Option<String>,
    pub arbitration_fee_pct: Option<String>,
    pub arbitration_fee_amount: Option<String>,
    pub deposits_baseline_amount: Option<String>,
    pub deposits_baseline_as_of: Option<String>,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

#[derive(Queryable, Selectable, Insertable, Debug, Clone)]
#[diesel(table_name = crate::schema::envelope_rules)]
pub struct EnvelopeRuleDB {
    pub envelope_type: String,
    pub kind: String,
    pub value: String,
    pub effective_from: String,
    pub source_url: Option<String>,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

fn unreadable(what: &str) -> Error {
    Error::Database(DatabaseError::Internal(format!(
        "Stored envelope {what} cannot be read"
    )))
}

fn date(value: &Option<String>, what: &str) -> Result<Option<NaiveDate>> {
    value
        .as_deref()
        .map(|value| NaiveDate::parse_from_str(value, "%Y-%m-%d").map_err(|_| unreadable(what)))
        .transpose()
}

fn decimal(value: &Option<String>, what: &str) -> Result<Option<Decimal>> {
    value
        .as_deref()
        .map(|value| Decimal::from_str(value).map_err(|_| unreadable(what)))
        .transpose()
}

pub(crate) fn date_text(value: Option<NaiveDate>) -> Option<String> {
    value.map(|date| date.format("%Y-%m-%d").to_string())
}

fn decimal_text(value: Option<Decimal>) -> Option<String> {
    value.map(|value| value.normalize().to_string())
}

impl AccountEnvelopeDB {
    pub fn from_facts(account_id: &str, facts: &EnvelopeFacts, now: NaiveDateTime) -> Self {
        Self {
            account_id: account_id.to_string(),
            envelope_type: facts.envelope_type.as_str().to_string(),
            opening_date: date_text(facts.opening_date),
            first_deposit_date: date_text(facts.first_deposit_date),
            holder: facts.holder.clone(),
            management_fee_pct: decimal_text(facts.fees.management_fee_pct),
            deposit_fee_pct: decimal_text(facts.fees.deposit_fee_pct),
            custody_fee_pct: decimal_text(facts.fees.custody_fee_pct),
            custody_fee_amount: decimal_text(facts.fees.custody_fee_amount),
            arbitration_fee_pct: decimal_text(facts.fees.arbitration_fee_pct),
            arbitration_fee_amount: decimal_text(facts.fees.arbitration_fee_amount),
            deposits_baseline_amount: decimal_text(
                facts.deposits_baseline.as_ref().map(|b| b.amount),
            ),
            deposits_baseline_as_of: date_text(facts.deposits_baseline.as_ref().map(|b| b.as_of)),
            created_at: now,
            updated_at: now,
        }
    }

    pub fn into_domain(self) -> Result<AccountEnvelope> {
        let baseline = match (
            decimal(&self.deposits_baseline_amount, "baseline amount")?,
            date(&self.deposits_baseline_as_of, "baseline date")?,
        ) {
            (Some(amount), Some(as_of)) => Some(DepositsBaseline { amount, as_of }),
            _ => None,
        };
        Ok(AccountEnvelope {
            facts: EnvelopeFacts {
                envelope_type: EnvelopeType::from_code(&self.envelope_type)
                    .map_err(|_| unreadable("type"))?,
                opening_date: date(&self.opening_date, "opening date")?,
                first_deposit_date: date(&self.first_deposit_date, "first versement date")?,
                holder: self.holder,
                fees: EnvelopeFees {
                    management_fee_pct: decimal(&self.management_fee_pct, "fee")?,
                    deposit_fee_pct: decimal(&self.deposit_fee_pct, "fee")?,
                    custody_fee_pct: decimal(&self.custody_fee_pct, "fee")?,
                    custody_fee_amount: decimal(&self.custody_fee_amount, "fee")?,
                    arbitration_fee_pct: decimal(&self.arbitration_fee_pct, "fee")?,
                    arbitration_fee_amount: decimal(&self.arbitration_fee_amount, "fee")?,
                },
                deposits_baseline: baseline,
            },
            account_id: self.account_id,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

impl EnvelopeRuleDB {
    pub fn into_domain(self) -> Result<EnvelopeRule> {
        Ok(EnvelopeRule {
            envelope_type: EnvelopeType::from_code(&self.envelope_type)
                .map_err(|_| unreadable("rule type"))?,
            kind: EnvelopeRuleKind::from_code(&self.kind).map_err(|_| unreadable("rule kind"))?,
            value: Decimal::from_str(&self.value).map_err(|_| unreadable("rule value"))?,
            effective_from: NaiveDate::parse_from_str(&self.effective_from, "%Y-%m-%d")
                .map_err(|_| unreadable("rule date"))?,
            source_url: self.source_url,
        })
    }
}

pub(crate) fn rule_value_text(value: Decimal) -> String {
    value.normalize().to_string()
}
