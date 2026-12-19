//! SQLite storage of account envelopes and their dated rules, the funds'
//! ongoing charges and the settings of « Fiscalité et frais ».

mod model;
mod repository;
mod repository_fiscal;

pub use model::{AccountEnvelopeDB, EnvelopeRuleDB};
pub use repository::EnvelopeRepository;

#[cfg(test)]
mod repository_fiscal_tests;
#[cfg(test)]
mod repository_tests;
