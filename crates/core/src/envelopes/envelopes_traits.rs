use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};

use super::envelopes_fiscal::{AssetOngoingCharges, FiscalOverview, FiscalSettings};
use super::envelopes_fiscal_provider::ProviderChargesRead;
use super::envelopes_model::{
    AccountEnvelope, AccountEnvelopeOverview, EnvelopeFacts, EnvelopeFlowActivity, EnvelopeRule,
    EnvelopeRuleSet,
};
use crate::errors::{Error, Result};
use rust_decimal::Decimal;

fn fiscal_unavailable() -> Error {
    Error::Unexpected("Latent tax and fees are not configured".to_string())
}

/// Storage of account envelopes and of the dated rules.
#[async_trait]
pub trait EnvelopeRepositoryTrait: Send + Sync {
    fn list_envelopes(&self) -> Result<Vec<AccountEnvelope>>;
    fn get_envelope(&self, account_id: &str) -> Result<Option<AccountEnvelope>>;
    /// Store `proposed` for the account (`None` removes its envelope), but
    /// only when the stored facts still equal `expected` (`None`: no
    /// envelope). Returns the envelope stored afterwards.
    async fn replace_envelope(
        &self,
        account_id: &str,
        expected: Option<EnvelopeFacts>,
        proposed: Option<EnvelopeFacts>,
    ) -> Result<Option<AccountEnvelope>>;
    /// Store `facts` for the account whatever it had.
    async fn upsert_envelope(
        &self,
        account_id: &str,
        facts: EnvelopeFacts,
    ) -> Result<AccountEnvelope>;
    async fn delete_envelope(&self, account_id: &str) -> Result<()>;

    fn list_rules(&self) -> Result<Vec<EnvelopeRule>>;
    /// Replace every rule dated `set.effective_from` with `set.rules`.
    async fn replace_rule_set(&self, set: EnvelopeRuleSet) -> Result<()>;
    async fn delete_rule_set(&self, effective_from: NaiveDate) -> Result<()>;
}

/// Reads the activities that may be versements.
pub trait EnvelopeActivityReaderTrait: Send + Sync {
    /// DEPOSIT, TRANSFER_IN, TRANSFER_OUT and CREDIT activities of the
    /// accounts, posted on or after `since` (all of them when `None`).
    fn get_envelope_flow_activities(
        &self,
        account_ids: &[String],
        since: Option<DateTime<Utc>>,
    ) -> Result<Vec<EnvelopeFlowActivity>>;
}

#[async_trait]
pub trait EnvelopeServiceTrait: Send + Sync {
    /// Every open account that can hold an envelope (not archived, not a
    /// credit card), with its envelope or a suggestion.
    fn get_overviews(&self) -> Result<Vec<AccountEnvelopeOverview>>;
    fn get_account_overview(&self, account_id: &str) -> Result<AccountEnvelopeOverview>;
    /// Confirm or edit an account's envelope.
    async fn save_envelope(
        &self,
        account_id: &str,
        facts: EnvelopeFacts,
    ) -> Result<AccountEnvelopeOverview>;
    async fn delete_envelope(&self, account_id: &str) -> Result<()>;
    /// Save a change reviewed against `expected`; refused when the stored
    /// envelope changed since.
    async fn save_envelope_reviewed(
        &self,
        account_id: &str,
        expected: Option<EnvelopeFacts>,
        proposed: Option<EnvelopeFacts>,
    ) -> Result<AccountEnvelopeOverview>;

    fn get_rules(&self) -> Result<Vec<EnvelopeRule>>;
    async fn save_rule_set(&self, set: EnvelopeRuleSet) -> Result<Vec<EnvelopeRule>>;
    async fn delete_rule_set(&self, effective_from: NaiveDate) -> Result<Vec<EnvelopeRule>>;

    /// Today in the user's timezone.
    fn today(&self) -> NaiveDate;

    /// « Fiscalité et frais » of every active account: latent tax, value
    /// after tax, next milestone, fees and their projection. The return
    /// assumption defaults to the stored one.
    async fn get_fiscal_overview(
        &self,
        _assumed_return_pct: Option<Decimal>,
    ) -> Result<FiscalOverview> {
        Err(fiscal_unavailable())
    }
    async fn save_fiscal_settings(&self, _settings: FiscalSettings) -> Result<FiscalSettings> {
        Err(fiscal_unavailable())
    }
    /// A fund's ongoing charges: entered, from the provider, and used.
    fn get_asset_ongoing_charges(&self, _asset_id: &str) -> Result<AssetOngoingCharges> {
        Err(fiscal_unavailable())
    }
    /// Enter a fund's ongoing charges (percent per year); `None` goes back
    /// to the provider's figure.
    async fn save_asset_ongoing_charges(
        &self,
        _asset_id: &str,
        _pct: Option<Decimal>,
    ) -> Result<AssetOngoingCharges> {
        Err(fiscal_unavailable())
    }
    /// Ask the market data provider for the ongoing charges of the given
    /// funds, or of the funds held, whose charges are unknown; the figure is
    /// kept on the asset.
    async fn read_provider_ongoing_charges(
        &self,
        _asset_ids: Option<Vec<String>>,
    ) -> Result<ProviderChargesRead> {
        Err(fiscal_unavailable())
    }
}
