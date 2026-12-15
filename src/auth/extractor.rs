//! Request extractors (T018, FR-003, FR-012).
//!
//! Authorization is a type-level property: a handler that takes [`AdminUser`] cannot run for a
//! `REQUESTER`, so forgetting the check is a compile error rather than a leak.

use axum::extract::FromRequestParts;
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use uuid::Uuid;

use crate::domain::role::UserRole;
use crate::error::ApiError;
use crate::state::AppState;

use super::jwt::decode_token;

/// An authenticated caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthUser {
    /// The caller's user id.
    pub id: Uuid,
    /// The caller's role.
    pub role: UserRole,
}

impl AuthUser {
    /// Whether this caller may perform admin-only actions.
    pub const fn is_admin(&self) -> bool {
        self.role.is_admin()
    }
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let header = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .ok_or_else(|| ApiError::Unauthenticated("missing Authorization header".to_owned()))?;

        let token = header
            .strip_prefix("Bearer ")
            .or_else(|| header.strip_prefix("bearer "))
            .map(str::trim)
            .filter(|token| !token.is_empty())
            .ok_or_else(|| {
                ApiError::Unauthenticated(
                    "Authorization header must use the Bearer scheme".to_owned(),
                )
            })?;

        let claims = decode_token(token, &state.jwt_secret)?;

        Ok(Self {
            id: claims.user_id()?,
            role: claims.role,
        })
    }
}

/// An authenticated caller who is also an Admin.
///
/// Extract this instead of [`AuthUser`] on every admin-only endpoint; `REQUESTER` callers get
/// `403 FORBIDDEN`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdminUser(pub AuthUser);

impl FromRequestParts<AppState> for AdminUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let user = AuthUser::from_request_parts(parts, state).await?;

        if user.is_admin() {
            Ok(Self(user))
        } else {
            Err(ApiError::Forbidden(
                "this endpoint requires the ADMIN role".to_owned(),
            ))
        }
    }
}

impl std::ops::Deref for AdminUser {
    type Target = AuthUser;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
