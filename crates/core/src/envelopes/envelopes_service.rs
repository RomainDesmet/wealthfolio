use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use chrono::NaiveDate;
use rust_decimal::Decimal;

use super::envelopes_fiscal::{AssetOngoingCharges, FiscalOverview, FiscalSettings};
use super::envelopes_fiscal_provider::ProviderChargesRead;
use super::envelopes_fiscal_traits::EnvelopeFiscalSources;
use super::envelopes_model::{
    AccountEnvelopeOverview, EnvelopeFacts, EnvelopeRule, EnvelopeRuleSet, RULES_CURRENCY,
};
use super::envelopes_overview::{
    build_overviews, can_hold_envelope, needed_data, Balance, OverviewInputs,
};
use super::envelopes_traits::{
    EnvelopeActivityReaderTrait, EnvelopeRepositoryTrait, EnvelopeServiceTrait,
};
use crate::accounts::{Account, AccountServiceTrait};
use crate::errors::{Error, Result, ValidationError};
use crate::fx::FxServiceTrait;
use crate::portfolio::valuation::ValuationServiceTrait;
use crate::utils::time_utils::{parse_user_timezone_or_default, user_today};

/// Reads and saves envelopes; the overviews are assembled by
/// [`build_overviews`] from what it reads.
pub struct EnvelopeService {
    pub(super) repository: Arc<dyn EnvelopeRepositoryTrait>,
    pub(super) account_service: Arc<dyn AccountServiceTrait>,
    pub(super) activities: Arc<dyn EnvelopeActivityReaderTrait>,
    pub(super) valuation_service: Arc<dyn ValuationServiceTrait>,
    pub(super) fx_service: Arc<dyn FxServiceTrait>,
    timezone: Arc<RwLock<String>>,
    /// Latent tax and fees: set by [`EnvelopeService::with_fiscal_sources`].
    pub(super) fiscal: Option<EnvelopeFiscalSources>,
}

fn invalid(message: impl Into<String>) -> Error {
    Error::Validation(ValidationError::InvalidInput(message.into()))
}

impl EnvelopeService {
    pub fn new(
        repository: Arc<dyn EnvelopeRepositoryTrait>,
        account_service: Arc<dyn AccountServiceTrait>,
        activities: Arc<dyn EnvelopeActivityReaderTrait>,
        valuation_service: Arc<dyn ValuationServiceTrait>,
        fx_service: Arc<dyn FxServiceTrait>,
        timezone: Arc<RwLock<String>>,
    ) -> Self {
        Self {
            repository,
            account_service,
            activities,
            valuation_service,
            fx_service,
            timezone,
            fiscal: None,
        }
    }

    pub(super) fn user_timezone(&self) -> chrono_tz::Tz {
        parse_user_timezone_or_default(
            &self
                .timezone
                .read()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        )
    }

    pub(super) fn to_euros(
        &self,
        amount: Decimal,
        currency: &str,
        date: Option<NaiveDate>,
    ) -> Option<Decimal> {
        if currency.eq_ignore_ascii_case(RULES_CURRENCY) {
            return Some(amount);
        }
        match date {
            Some(date) => {
                self.fx_service
                    .convert_currency_for_date(amount, currency, RULES_CURRENCY, date)
            }
            None => self
                .fx_service
                .convert_currency(amount, currency, RULES_CURRENCY),
        }
        .ok()
    }

    fn overviews(&self, only: Option<&str>) -> Result<Vec<AccountEnvelopeOverview>> {
        let accounts: Vec<Account> = self
            .account_service
            .get_all_accounts()?
            .into_iter()
            .filter(can_hold_envelope)
            .collect();
        let envelopes = self.repository.list_envelopes()?;
        let rules = self.repository.list_rules()?;
        let inputs = OverviewInputs {
            accounts: &accounts,
            envelopes: &envelopes,
            rules: &rules,
            today: self.today(),
            tz: self.user_timezone(),
        };
        let needed = needed_data(&inputs, only);
        let flows = if needed.deposit_account_ids.is_empty() {
            Vec::new()
        } else {
            self.activities
                .get_envelope_flow_activities(&needed.deposit_account_ids, None)?
        };
        let balances: HashMap<String, Balance> = if needed.balance_account_ids.is_empty() {
            HashMap::new()
        } else {
            self.valuation_service
                .get_latest_valuations(&needed.balance_account_ids)?
                .into_iter()
                .map(|v| {
                    (
                        v.account_id,
                        Balance {
                            value: v.total_value,
                            currency: v.account_currency,
                            valued_on: v.valuation_date,
                        },
                    )
                })
                .collect()
        };
        let to_euros = |amount: Decimal, currency: &str, date: Option<NaiveDate>| {
            self.to_euros(amount, currency, date)
        };
        Ok(build_overviews(&inputs, only, &flows, &balances, &to_euros))
    }

    fn checked_account(&self, account_id: &str) -> Result<Account> {
        let account = self.account_service.get_account(account_id)?;
        if !can_hold_envelope(&account) {
            return Err(invalid(
                "Archived accounts and credit cards have no envelope",
            ));
        }
        Ok(account)
    }

    fn prepared(&self, facts: EnvelopeFacts) -> Result<EnvelopeFacts> {
        let facts = facts.normalized();
        facts.validate(self.today())?;
        Ok(facts)
    }
}

/// Checks a rule set before it replaces the rules of its date.
pub fn validate_rule_set(set: &EnvelopeRuleSet) -> Result<()> {
    let mut seen = HashSet::new();
    for input in &set.rules {
        if !seen.insert((input.envelope_type, input.kind)) {
            return Err(invalid(format!(
                "{} {} is set twice",
                input.envelope_type,
                input.kind.as_str()
            )));
        }
        EnvelopeRule {
            envelope_type: input.envelope_type,
            kind: input.kind,
            value: input.value,
            effective_from: set.effective_from,
            source_url: input.source_url.clone(),
        }
        .validate()?;
    }
    Ok(())
}

#[async_trait]
impl EnvelopeServiceTrait for EnvelopeService {
    fn get_overviews(&self) -> Result<Vec<AccountEnvelopeOverview>> {
        self.overviews(None)
    }

    fn get_account_overview(&self, account_id: &str) -> Result<AccountEnvelopeOverview> {
        self.checked_account(account_id)?;
        self.overviews(Some(account_id))?
            .into_iter()
            .next()
            .ok_or_else(|| invalid(format!("No account with id {account_id}")))
    }

    async fn save_envelope(
        &self,
        account_id: &str,
        facts: EnvelopeFacts,
    ) -> Result<AccountEnvelopeOverview> {
        self.checked_account(account_id)?;
        let facts = self.prepared(facts)?;
        self.repository.upsert_envelope(account_id, facts).await?;
        self.get_account_overview(account_id)
    }

    async fn delete_envelope(&self, account_id: &str) -> Result<()> {
        self.repository.delete_envelope(account_id).await
    }

    async fn save_envelope_reviewed(
        &self,
        account_id: &str,
        expected: Option<EnvelopeFacts>,
        proposed: Option<EnvelopeFacts>,
    ) -> Result<AccountEnvelopeOverview> {
        self.checked_account(account_id)?;
        let proposed = proposed.map(|facts| self.prepared(facts)).transpose()?;
        self.repository
            .replace_envelope(account_id, expected, proposed)
            .await?;
        self.get_account_overview(account_id)
    }

    fn get_rules(&self) -> Result<Vec<EnvelopeRule>> {
        self.repository.list_rules()
    }

    async fn save_rule_set(&self, set: EnvelopeRuleSet) -> Result<Vec<EnvelopeRule>> {
        validate_rule_set(&set)?;
        if set.rules.is_empty() {
            return Err(invalid("A dated rule set needs at least one rule"));
        }
        self.repository.replace_rule_set(set).await?;
        self.repository.list_rules()
    }

    async fn delete_rule_set(&self, effective_from: NaiveDate) -> Result<Vec<EnvelopeRule>> {
        let rules = self.repository.list_rules()?;
        let dates: BTreeSet<NaiveDate> = rules.iter().map(|rule| rule.effective_from).collect();
        if !dates.contains(&effective_from) {
            return Ok(rules);
        }
        if dates.len() == 1 {
            return Err(invalid("The only dated rules cannot be deleted"));
        }
        self.repository.delete_rule_set(effective_from).await?;
        self.repository.list_rules()
    }

    fn today(&self) -> NaiveDate {
        user_today(self.user_timezone())
    }

    async fn get_fiscal_overview(
        &self,
        assumed_return_pct: Option<Decimal>,
    ) -> Result<FiscalOverview> {
        self.fiscal_overview(assumed_return_pct).await
    }

    async fn save_fiscal_settings(&self, settings: FiscalSettings) -> Result<FiscalSettings> {
        self.store_fiscal_settings(settings).await
    }

    fn get_asset_ongoing_charges(&self, asset_id: &str) -> Result<AssetOngoingCharges> {
        self.ongoing_charges(asset_id)
    }

    async fn save_asset_ongoing_charges(
        &self,
        asset_id: &str,
        pct: Option<Decimal>,
    ) -> Result<AssetOngoingCharges> {
        self.store_ongoing_charges(asset_id, pct).await
    }

    async fn read_provider_ongoing_charges(
        &self,
        asset_ids: Option<Vec<String>>,
    ) -> Result<ProviderChargesRead> {
        self.read_provider_charges(asset_ids).await
    }
}
