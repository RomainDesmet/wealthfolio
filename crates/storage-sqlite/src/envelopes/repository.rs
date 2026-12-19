use std::sync::Arc;

use async_trait::async_trait;
use chrono::NaiveDate;
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use diesel::sqlite::SqliteConnection;

use wealthfolio_core::envelopes::{
    AccountEnvelope, EnvelopeFacts, EnvelopeRepositoryTrait, EnvelopeRule, EnvelopeRuleSet,
};
use wealthfolio_core::errors::{Error, ValidationError};
use wealthfolio_core::Result;

use super::model::{date_text, rule_value_text, AccountEnvelopeDB, EnvelopeRuleDB};
use crate::db::{get_connection, WriteHandle};
use crate::errors::StorageError;
use crate::schema::{account_envelopes, envelope_rules};

/// Account envelopes and envelope rules. Envelopes are kept on this device
/// only: they are not part of device sync.
pub struct EnvelopeRepository {
    pub(super) pool: Arc<Pool<ConnectionManager<SqliteConnection>>>,
    pub(super) writer: WriteHandle,
}

impl EnvelopeRepository {
    pub fn new(pool: Arc<Pool<ConnectionManager<SqliteConnection>>>, writer: WriteHandle) -> Self {
        Self { pool, writer }
    }
}

fn load_envelope(conn: &mut SqliteConnection, account_id: &str) -> Result<Option<AccountEnvelope>> {
    account_envelopes::table
        .find(account_id)
        .select(AccountEnvelopeDB::as_select())
        .first::<AccountEnvelopeDB>(conn)
        .optional()
        .map_err(StorageError::from)?
        .map(AccountEnvelopeDB::into_domain)
        .transpose()
}

fn write_envelope(
    conn: &mut SqliteConnection,
    account_id: &str,
    facts: &EnvelopeFacts,
) -> Result<AccountEnvelope> {
    let now = chrono::Utc::now().naive_utc();
    let row = AccountEnvelopeDB::from_facts(account_id, facts, now);
    let mut changes = row.clone();
    // An edit keeps the date the envelope was first confirmed.
    if let Some(existing) = load_envelope(conn, account_id)? {
        changes.created_at = existing.created_at;
    }
    diesel::insert_into(account_envelopes::table)
        .values(&row)
        .on_conflict(account_envelopes::account_id)
        .do_update()
        .set(&changes)
        .execute(conn)
        .map_err(StorageError::from)?;
    load_envelope(conn, account_id)?
        .ok_or_else(|| Error::Unexpected("The saved envelope cannot be read back".to_string()))
}

#[async_trait]
impl EnvelopeRepositoryTrait for EnvelopeRepository {
    fn list_envelopes(&self) -> Result<Vec<AccountEnvelope>> {
        let mut conn = get_connection(&self.pool)?;
        account_envelopes::table
            .select(AccountEnvelopeDB::as_select())
            .order(account_envelopes::account_id)
            .load::<AccountEnvelopeDB>(&mut conn)
            .map_err(StorageError::from)?
            .into_iter()
            .map(AccountEnvelopeDB::into_domain)
            .collect()
    }

    fn get_envelope(&self, account_id: &str) -> Result<Option<AccountEnvelope>> {
        let mut conn = get_connection(&self.pool)?;
        load_envelope(&mut conn, account_id)
    }

    async fn replace_envelope(
        &self,
        account_id: &str,
        expected: Option<EnvelopeFacts>,
        proposed: Option<EnvelopeFacts>,
    ) -> Result<Option<AccountEnvelope>> {
        let account_id = account_id.to_string();
        self.writer
            .exec(move |conn| {
                let stored = load_envelope(conn, &account_id)?.map(|envelope| envelope.facts);
                if stored != expected {
                    return Err(Error::Validation(ValidationError::InvalidInput(
                        "The account's envelope changed since it was reviewed; prepare the change again"
                            .to_string(),
                    )));
                }
                match proposed {
                    Some(facts) => write_envelope(conn, &account_id, &facts).map(Some),
                    None => {
                        diesel::delete(account_envelopes::table.find(&account_id))
                            .execute(conn)
                            .map_err(StorageError::from)?;
                        Ok(None)
                    }
                }
            })
            .await
    }

    async fn upsert_envelope(
        &self,
        account_id: &str,
        facts: EnvelopeFacts,
    ) -> Result<AccountEnvelope> {
        let account_id = account_id.to_string();
        self.writer
            .exec(move |conn| write_envelope(conn, &account_id, &facts))
            .await
    }

    async fn delete_envelope(&self, account_id: &str) -> Result<()> {
        let account_id = account_id.to_string();
        self.writer
            .exec(move |conn| {
                diesel::delete(account_envelopes::table.find(&account_id))
                    .execute(conn)
                    .map_err(StorageError::from)?;
                Ok(())
            })
            .await
    }

    fn list_rules(&self) -> Result<Vec<EnvelopeRule>> {
        let mut conn = get_connection(&self.pool)?;
        envelope_rules::table
            .select(EnvelopeRuleDB::as_select())
            .order((
                envelope_rules::effective_from,
                envelope_rules::envelope_type,
                envelope_rules::kind,
            ))
            .load::<EnvelopeRuleDB>(&mut conn)
            .map_err(StorageError::from)?
            .into_iter()
            .map(EnvelopeRuleDB::into_domain)
            .collect()
    }

    async fn replace_rule_set(&self, set: EnvelopeRuleSet) -> Result<()> {
        self.writer
            .exec(move |conn| {
                let date = date_text(Some(set.effective_from)).unwrap_or_default();
                diesel::delete(
                    envelope_rules::table.filter(envelope_rules::effective_from.eq(&date)),
                )
                .execute(conn)
                .map_err(StorageError::from)?;
                let now = chrono::Utc::now().naive_utc();
                let rows: Vec<EnvelopeRuleDB> = set
                    .rules
                    .iter()
                    .map(|rule| EnvelopeRuleDB {
                        envelope_type: rule.envelope_type.as_str().to_string(),
                        kind: rule.kind.as_str().to_string(),
                        value: rule_value_text(rule.value),
                        effective_from: date.clone(),
                        source_url: rule
                            .source_url
                            .as_deref()
                            .map(str::trim)
                            .filter(|url| !url.is_empty())
                            .map(str::to_string),
                        created_at: now,
                        updated_at: now,
                    })
                    .collect();
                diesel::insert_into(envelope_rules::table)
                    .values(&rows)
                    .execute(conn)
                    .map_err(StorageError::from)?;
                Ok(())
            })
            .await
    }

    async fn delete_rule_set(&self, effective_from: NaiveDate) -> Result<()> {
        self.writer
            .exec(move |conn| {
                let date = date_text(Some(effective_from)).unwrap_or_default();
                diesel::delete(
                    envelope_rules::table.filter(envelope_rules::effective_from.eq(date)),
                )
                .execute(conn)
                .map_err(StorageError::from)?;
                Ok(())
            })
            .await
    }
}
