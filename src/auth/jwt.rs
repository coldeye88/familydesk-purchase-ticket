//! HS256 JWT issue and decode (T017).
//!
//! Claims are `sub` (user UUID), `role`, `iat`, and `exp`. Every failure maps to
//! [`ApiError::Unauthenticated`] so a client learns nothing about why a token was rejected.

use std::time::Duration;

use chrono::{DateTime, Utc};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::role::UserRole;
use crate::error::ApiError;

/// The token payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    /// Subject — the user's UUID as a string.
    pub sub: String,
    /// The caller's role.
    pub role: UserRole,
    /// Issued at (Unix seconds).
    pub iat: i64,
    /// Expiry (Unix seconds).
    pub exp: i64,
}

impl Claims {
    /// The subject parsed back into a UUID.
    pub fn user_id(&self) -> Result<Uuid, ApiError> {
        Uuid::parse_str(&self.sub)
            .map_err(|_| ApiError::Unauthenticated("malformed token".to_owned()))
    }

    /// Whether the token has expired at `now`.
    pub fn is_expired(&self, now: DateTime<Utc>) -> bool {
        self.exp <= now.timestamp()
    }
}

/// Issue a signed token and report when it expires.
pub fn issue_token(
    user_id: Uuid,
    role: UserRole,
    secret: &[u8],
    ttl: Duration,
) -> Result<(String, DateTime<Utc>), ApiError> {
    let issued_at = Utc::now();
    let expires_at = issued_at
        + chrono::Duration::from_std(ttl).map_err(|_| {
            ApiError::internal_msg("jwt", std::io::Error::other("ttl out of range"))
        })?;

    let claims = Claims {
        sub: user_id.to_string(),
        role,
        iat: issued_at.timestamp(),
        exp: expires_at.timestamp(),
    };

    let token = jsonwebtoken::encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &EncodingKey::from_secret(secret),
    )
    .map_err(|err| ApiError::internal_msg("jwt encode", err))?;

    Ok((token, expires_at))
}

/// Verify a token's signature and expiry, returning its claims.
pub fn decode_token(token: &str, secret: &[u8]) -> Result<Claims, ApiError> {
    let mut validation = Validation::new(Algorithm::HS256);
    validation.validate_exp = true;

    jsonwebtoken::decode::<Claims>(token, &DecodingKey::from_secret(secret), &validation)
        .map(|data| data.claims)
        .map_err(|_| ApiError::Unauthenticated("missing, malformed, or expired token".to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &[u8] = b"0123456789abcdef0123456789abcdef";

    fn round_trip() -> (Uuid, UserRole, Claims) {
        let id = Uuid::new_v4();
        let (token, _expires) =
            issue_token(id, UserRole::Requester, SECRET, Duration::from_secs(3600)).expect("issue");
        let claims = decode_token(&token, SECRET).expect("decode");
        (id, UserRole::Requester, claims)
    }

    #[test]
    fn round_trips_identity_and_role() {
        let (id, role, claims) = round_trip();
        assert_eq!(claims.user_id().expect("uuid"), id);
        assert_eq!(claims.role, role);
    }

    #[test]
    fn wrong_secret_is_rejected() {
        let (token, _) = issue_token(
            Uuid::new_v4(),
            UserRole::Admin,
            SECRET,
            Duration::from_secs(60),
        )
        .expect("issue");

        assert!(matches!(
            decode_token(&token, b"wrong-secret-wrong-secret-wrong!"),
            Err(ApiError::Unauthenticated(_))
        ));
    }

    #[test]
    fn malformed_token_is_rejected() {
        assert!(matches!(
            decode_token("not.a.jwt", SECRET),
            Err(ApiError::Unauthenticated(_))
        ));
    }

    #[test]
    fn expired_token_is_rejected() {
        let claims = Claims {
            sub: Uuid::new_v4().to_string(),
            role: UserRole::Admin,
            iat: 0,
            exp: 1,
        };

        let token = jsonwebtoken::encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &EncodingKey::from_secret(SECRET),
        )
        .expect("encode");

        assert!(matches!(
            decode_token(&token, SECRET),
            Err(ApiError::Unauthenticated(_))
        ));
    }
}
