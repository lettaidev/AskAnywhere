//! Opt-in local history of finished answers (encrypted, capped). See [`history_store`].

pub mod history_store;

pub use history_store::{Crypto, HistoryEntry, HistoryStore};
