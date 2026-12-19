//! When the computed alerts go stale before their few minutes are up: a change to the data
//! they read. The domain events (activities, accounts, holdings, a device sync) reach the
//! alerts through [`AlertsInvalidatingSink`]; the changes without an event (goals,
//! envelopes, Treasury and Spending settings) call [`AlertsFreshness::invalidate`] from the
//! host (the web server does it for every change request).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use wealthfolio_core::events::{DomainEvent, DomainEventSink};

/// A generation number: a cached computation made at an older generation is stale.
#[derive(Debug, Default)]
pub struct AlertsFreshness(AtomicU64);

impl AlertsFreshness {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn generation(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }

    /// The data the alerts read changed: the next read computes them again.
    pub fn invalidate(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }

    /// Invalidates on the events that change what the alerts read. New prices only move
    /// the shares and ceilings a little: they wait for the cache's few minutes.
    pub fn on_event(&self, event: &DomainEvent) {
        match event {
            DomainEvent::ActivitiesChanged { .. }
            | DomainEvent::AssetSplitActivitiesChanged { .. }
            | DomainEvent::HoldingsChanged { .. }
            | DomainEvent::AccountsChanged { .. }
            | DomainEvent::AssetsMerged { .. }
            | DomainEvent::AssetClassificationsChanged { .. }
            | DomainEvent::TrackingModeChanged { .. }
            | DomainEvent::DeviceSyncPullComplete => self.invalidate(),
            DomainEvent::PriceHistoryChanged
            | DomainEvent::AssetsCreated { .. }
            | DomainEvent::AssetsUpdated { .. } => {}
        }
    }
}

/// The host's event sink, telling the alerts about each event on its way.
pub struct AlertsInvalidatingSink {
    inner: Arc<dyn DomainEventSink>,
    freshness: Arc<AlertsFreshness>,
}

impl AlertsInvalidatingSink {
    pub fn new(inner: Arc<dyn DomainEventSink>, freshness: Arc<AlertsFreshness>) -> Self {
        Self { inner, freshness }
    }
}

impl DomainEventSink for AlertsInvalidatingSink {
    fn emit(&self, event: DomainEvent) {
        self.freshness.on_event(&event);
        self.inner.emit(event);
    }

    fn emit_batch(&self, events: Vec<DomainEvent>) {
        for event in &events {
            self.freshness.on_event(event);
        }
        self.inner.emit_batch(events);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wealthfolio_core::events::MockDomainEventSink;

    #[test]
    fn a_data_event_makes_the_alerts_stale_and_still_reaches_the_host() {
        let freshness = AlertsFreshness::new();
        let host = Arc::new(MockDomainEventSink::new());
        let sink = AlertsInvalidatingSink::new(host.clone(), freshness.clone());
        let before = freshness.generation();
        sink.emit(DomainEvent::PriceHistoryChanged);
        assert_eq!(freshness.generation(), before);
        sink.emit(DomainEvent::ActivitiesChanged {
            account_ids: vec!["a".into()],
            asset_ids: vec![],
            currencies: vec![],
            earliest_activity_at_utc: None,
        });
        assert_eq!(freshness.generation(), before + 1);
        sink.emit_batch(vec![
            DomainEvent::DeviceSyncPullComplete,
            DomainEvent::AccountsChanged {
                account_ids: vec![],
                currency_changes: vec![],
            },
        ]);
        assert_eq!(freshness.generation(), before + 3);
        assert_eq!(host.events().len(), 4);
    }
}
