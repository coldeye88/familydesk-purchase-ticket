//! Authentication and authorization primitives.
//!
//! - [`password`] — Argon2id hashing (T016, FR-018)
//! - [`jwt`] — HS256 issue and decode (T017)
//! - [`extractor`] — `AuthUser` / `AdminUser` extractors (T018, FR-003, FR-012)

pub mod extractor;
pub mod jwt;
pub mod password;
