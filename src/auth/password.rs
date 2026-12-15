//! Argon2id password hashing (T016, FR-018).
//!
//! `Argon2::default()` is Argon2id v0x13 with 19 MiB, 2 iterations, and 1 lane — the
//! OWASP-recommended parameters from research.md R4. Hashes are PHC strings, so the
//! parameters travel with the hash.

use argon2::Argon2;
use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use thiserror::Error;

/// Why hashing or verification failed.
#[derive(Debug, Error)]
pub enum PasswordError {
    /// The Argon2 parameters or salt were rejected.
    #[error("failed to hash password: {0}")]
    Hash(String),

    /// The stored hash is not a valid PHC string.
    #[error("stored password hash is malformed: {0}")]
    MalformedHash(String),
}

/// Hash a plaintext password with a fresh random salt.
pub fn hash_password(plain: &str) -> Result<String, PasswordError> {
    let salt = SaltString::generate(&mut OsRng);

    Argon2::default()
        .hash_password(plain.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|err| PasswordError::Hash(err.to_string()))
}

/// Verify a plaintext password against a stored PHC hash.
///
/// Returns `Ok(false)` for a wrong password and `Err` only when the stored hash is malformed,
/// so callers can keep the two apart.
pub fn verify_password(stored_hash: &str, plain: &str) -> Result<bool, PasswordError> {
    let parsed = PasswordHash::new(stored_hash)
        .map_err(|err| PasswordError::MalformedHash(err.to_string()))?;

    Ok(Argon2::default()
        .verify_password(plain.as_bytes(), &parsed)
        .is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_is_argon2id_phc_string() {
        let hash = hash_password("correct horse battery staple").expect("hash");
        assert!(hash.starts_with("$argon2id$v=19$"), "{hash}");
    }

    #[test]
    fn same_password_hashes_differently() {
        let first = hash_password("same").expect("hash");
        let second = hash_password("same").expect("hash");
        assert_ne!(first, second, "salt must be random per hash");
    }

    #[test]
    fn correct_password_verifies() {
        let hash = hash_password("dev-password-bob").expect("hash");
        assert!(verify_password(&hash, "dev-password-bob").expect("verify"));
    }

    #[test]
    fn wrong_password_does_not_verify() {
        let hash = hash_password("dev-password-bob").expect("hash");
        assert!(!verify_password(&hash, "dev-password-alice").expect("verify"));
    }

    #[test]
    fn malformed_hash_is_reported() {
        assert!(matches!(
            verify_password("not-a-phc-string", "x"),
            Err(PasswordError::MalformedHash(_))
        ));
    }
}
