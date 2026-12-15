//! `UserRole` — `ADMIN` or `REQUESTER` (T014, FR-002).

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// A family member's authorization level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[sqlx(type_name = "user_role", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum UserRole {
    /// The father. Reviews, decides, purchases, completes, and sees every ticket.
    Admin,
    /// The wife and children. Create, track, and cancel their own tickets.
    Requester,
}

impl UserRole {
    /// The wire and database representation.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Admin => "ADMIN",
            Self::Requester => "REQUESTER",
        }
    }

    /// Whether this role may perform admin-only actions.
    pub const fn is_admin(self) -> bool {
        matches!(self, Self::Admin)
    }
}

impl fmt::Display for UserRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for UserRole {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_uppercase().as_str() {
            "ADMIN" => Ok(Self::Admin),
            "REQUESTER" => Ok(Self::Requester),
            other => Err(format!("unknown role `{other}`")),
        }
    }
}
