//! Ongoing charges entered per fund and the « Fiscalité et frais » settings.
//! Decimals are stored as text.

use std::str::FromStr;

use async_trait::async_trait;
use diesel::prelude::*;
use rust_decimal::Decimal;

use wealthfolio_core::envelopes::{EnvelopeFiscalRepositoryTrait, FiscalSettings, Household};
use wealthfolio_core::errors::{DatabaseError, Error};
use wealthfolio_core::Result;

use super::EnvelopeRepository;
use crate::db::get_connection;
use crate::errors::StorageError;
use crate::schema::{asset_ongoing_charges, envelope_settings};

const HOUSEHOLD: &str = "HOUSEHOLD";
const ASSUMED_RETURN_PCT: &str = "ASSUMED_RETURN_PCT";

fn unreadable(what: &str) -> Error {
    Error::Database(DatabaseError::Internal(format!(
        "Stored {what} cannot be read"
    )))
}

fn decimal(text: &str, what: &str) -> Result<Decimal> {
    Decimal::from_str(text).map_err(|_| unreadable(what))
}

#[async_trait]
impl EnvelopeFiscalRepositoryTrait for EnvelopeRepository {
    fn list_ongoing_charges(&self) -> Result<Vec<(String, Decimal)>> {
        let mut conn = get_connection(&self.pool)?;
        asset_ongoing_charges::table
            .select((
                asset_ongoing_charges::asset_id,
                asset_ongoing_charges::ongoing_charges_pct,
            ))
            .order(asset_ongoing_charges::asset_id)
            .load::<(String, String)>(&mut conn)
            .map_err(StorageError::from)?
            .into_iter()
            .map(|(asset_id, pct)| Ok((asset_id, decimal(&pct, "ongoing charges")?)))
            .collect()
    }

    fn get_ongoing_charges(&self, asset_id: &str) -> Result<Option<Decimal>> {
        let mut conn = get_connection(&self.pool)?;
        asset_ongoing_charges::table
            .find(asset_id)
            .select(asset_ongoing_charges::ongoing_charges_pct)
            .first::<String>(&mut conn)
            .optional()
            .map_err(StorageError::from)?
            .map(|pct| decimal(&pct, "ongoing charges"))
            .transpose()
    }

    async fn set_ongoing_charges(&self, asset_id: &str, pct: Option<Decimal>) -> Result<()> {
        let asset_id = asset_id.to_string();
        self.writer
            .exec(move |conn| {
                match pct {
                    Some(pct) => {
                        let now = chrono::Utc::now().naive_utc();
                        let text = pct.normalize().to_string();
                        diesel::insert_into(asset_ongoing_charges::table)
                            .values((
                                asset_ongoing_charges::asset_id.eq(&asset_id),
                                asset_ongoing_charges::ongoing_charges_pct.eq(&text),
                                asset_ongoing_charges::created_at.eq(now),
                                asset_ongoing_charges::updated_at.eq(now),
                            ))
                            .on_conflict(asset_ongoing_charges::asset_id)
                            .do_update()
                            .set((
                                asset_ongoing_charges::ongoing_charges_pct.eq(&text),
                                asset_ongoing_charges::updated_at.eq(now),
                            ))
                            .execute(conn)
                            .map_err(StorageError::from)?;
                    }
                    None => {
                        diesel::delete(asset_ongoing_charges::table.find(&asset_id))
                            .execute(conn)
                            .map_err(StorageError::from)?;
                    }
                }
                Ok(())
            })
            .await
    }

    fn get_fiscal_settings(&self) -> Result<FiscalSettings> {
        let mut conn = get_connection(&self.pool)?;
        let rows = envelope_settings::table
            .select((envelope_settings::key, envelope_settings::value))
            .load::<(String, String)>(&mut conn)
            .map_err(StorageError::from)?;
        let mut settings = FiscalSettings::default();
        for (key, value) in rows {
            match key.as_str() {
                HOUSEHOLD => {
                    settings.household =
                        Household::from_code(&value).ok_or_else(|| unreadable("household"))?
                }
                ASSUMED_RETURN_PCT => {
                    settings.assumed_return_pct = decimal(&value, "assumed return")?
                }
                _ => {}
            }
        }
        Ok(settings)
    }

    async fn save_fiscal_settings(&self, settings: FiscalSettings) -> Result<()> {
        self.writer
            .exec(move |conn| {
                let now = chrono::Utc::now().naive_utc();
                for (key, value) in [
                    (HOUSEHOLD, settings.household.as_str().to_string()),
                    (
                        ASSUMED_RETURN_PCT,
                        settings.assumed_return_pct.normalize().to_string(),
                    ),
                ] {
                    diesel::insert_into(envelope_settings::table)
                        .values((
                            envelope_settings::key.eq(key),
                            envelope_settings::value.eq(&value),
                            envelope_settings::updated_at.eq(now),
                        ))
                        .on_conflict(envelope_settings::key)
                        .do_update()
                        .set((
                            envelope_settings::value.eq(&value),
                            envelope_settings::updated_at.eq(now),
                        ))
                        .execute(conn)
                        .map_err(StorageError::from)?;
                }
                Ok(())
            })
            .await
    }
}
