use anyhow::Result;
use async_trait::async_trait;

/// Writes a refund's link and what it inherits in one transaction.
#[async_trait]
pub trait RefundLinkRepositoryTrait: Send + Sync {
    /// Links the refund to these purchases, or unlinks it when the list is
    /// empty, then applies what it inherits from them: their spending
    /// category (or categories) and their event. Unlinking keeps the category
    /// and event the refund last inherited, as its own.
    async fn set_refund_originals(&self, refund_id: &str, original_ids: Vec<String>) -> Result<()>;
}
