use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use rust_decimal::Decimal;

use super::envelopes_fiscal::FiscalSettings;
use crate::assets::{AssetRepositoryTrait, AssetServiceTrait};
use crate::errors::Result;
use crate::portfolio::holdings::HoldingsServiceTrait;
use crate::quotes::QuoteServiceTrait;

/// Storage of the funds' ongoing charges entered by the user and of the
/// « Fiscalité et frais » settings. Kept on this device, like envelopes.
#[async_trait]
pub trait EnvelopeFiscalRepositoryTrait: Send + Sync {
    /// Ongoing charges entered per asset, percent per year.
    fn list_ongoing_charges(&self) -> Result<Vec<(String, Decimal)>>;
    fn get_ongoing_charges(&self, asset_id: &str) -> Result<Option<Decimal>>;
    /// Store the entered value; `None` removes it (the provider's applies).
    async fn set_ongoing_charges(&self, asset_id: &str, pct: Option<Decimal>) -> Result<()>;

    /// The stored settings, or the defaults.
    fn get_fiscal_settings(&self) -> Result<FiscalSettings>;
    async fn save_fiscal_settings(&self, settings: FiscalSettings) -> Result<()>;
}

/// What the fiscal views read besides what envelopes already read.
#[derive(Clone)]
pub struct EnvelopeFiscalSources {
    pub repository: Arc<dyn EnvelopeFiscalRepositoryTrait>,
    pub holdings: Arc<dyn HoldingsServiceTrait>,
    pub assets: Arc<dyn AssetServiceTrait>,
    /// Reads a fund's ongoing charges from the market data provider.
    pub quotes: Arc<dyn QuoteServiceTrait>,
    /// Keeps the provider's ratio on the asset without a domain event: the
    /// ratio plays no part in any valuation, so nothing is recalculated.
    pub asset_store: Arc<dyn AssetRepositoryTrait>,
    pub base_currency: Arc<RwLock<String>>,
}
