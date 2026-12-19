//! SQLite storage of account envelopes and their dated rules.

mod model;
mod repository;

pub use model::{AccountEnvelopeDB, EnvelopeRuleDB};
pub use repository::EnvelopeRepository;

#[cfg(test)]
mod repository_tests;
