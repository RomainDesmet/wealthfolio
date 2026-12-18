//! Refunds linked to the purchases they pay back.
//!
//! A refund (a credit that nets against spending) can name the purchase, or
//! purchases, it pays back. The link lives on the refund itself, as the id
//! list under `metadata.refund_of`, so it travels with the refund wherever the
//! activity goes and disappears with it. While linked, the refund takes its
//! spending category — split across several categories when its purchases
//! sit in several — and its event from those purchases, so it nets exactly
//! where they were counted. The purchases' dates stay their own: a refund
//! still counts on the day it arrived.

mod inheritance;
mod model;
mod rule;
mod traits;

pub use inheritance::{
    allocate_proportionally, inherit, Inheritance, InheritedCategory, InheritedEvent, PurchaseShare,
};
pub use model::{
    metadata_with_refund_of, refund_ids_in_metadata, refund_original_ids, LinkRefundRequest,
    RefundLink, RefundLinkCandidate, RefundLinkCandidatesRequest, RefundLinkLine,
    RefundLinkOriginal, MAX_REFUND_ORIGINALS, REFUND_OF_METADATA_KEY,
};
pub use rule::{is_purchase, is_refund, linked_purchase_ids};
pub use traits::RefundLinkRepositoryTrait;
