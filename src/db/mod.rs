//! Persistence layer (SQLx / PostgreSQL).
//!
//! - [`users`] — user lookups (T020)
//! - [`tickets`] — ticket create/read, `apply_transition`, `load_history` (T021, T035, T050)

pub mod tickets;
pub mod users;
