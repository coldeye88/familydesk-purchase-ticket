//! User queries (T020).
//!
//! Columns are always listed explicitly so `password_hash` is loaded **only** by the login
//! lookup (FR-018).

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use crate::domain::role::UserRole;
use crate::domain::ticket::User;
use crate::error::ApiError;

/// A user row without the password hash.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct UserRow {
    /// Stable identifier.
    pub id: Uuid,
    /// Sign-in handle.
    pub username: String,
    /// Human label.
    pub display_name: String,
    /// Authorization level.
    pub role: UserRole,
    /// Creation time (UTC).
    pub created_at: DateTime<Utc>,
}

impl From<UserRow> for User {
    fn from(row: UserRow) -> Self {
        Self {
            id: row.id,
            username: row.username,
            display_name: row.display_name,
            role: row.role,
            created_at: row.created_at,
        }
    }
}

/// A user row together with its password hash. Only login ever builds this.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct UserCredentials {
    /// Stable identifier.
    pub id: Uuid,
    /// Sign-in handle.
    pub username: String,
    /// Human label.
    pub display_name: String,
    /// Authorization level.
    pub role: UserRole,
    /// Creation time (UTC).
    pub created_at: DateTime<Utc>,
    /// Argon2id PHC string.
    pub password_hash: String,
}

impl UserCredentials {
    /// Drop the hash, keeping only what the API may expose.
    pub fn into_user(self) -> UserRow {
        UserRow {
            id: self.id,
            username: self.username,
            display_name: self.display_name,
            role: self.role,
            created_at: self.created_at,
        }
    }
}

/// Find a user by username, case-insensitively (FR-001).
pub async fn find_by_username(
    pool: &PgPool,
    username: &str,
) -> Result<Option<UserCredentials>, ApiError> {
    sqlx::query_as::<_, UserCredentials>(
        "SELECT id, username, display_name, role, created_at, password_hash
           FROM users
          WHERE lower(username) = lower($1)",
    )
    .bind(username.trim())
    .fetch_optional(pool)
    .await
    .map_err(ApiError::from)
}

/// Find a user by id.
pub async fn find_by_id(pool: &PgPool, id: Uuid) -> Result<Option<UserRow>, ApiError> {
    sqlx::query_as::<_, UserRow>(
        "SELECT id, username, display_name, role, created_at
           FROM users
          WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(ApiError::from)
}
