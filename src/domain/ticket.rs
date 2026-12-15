//! `Ticket`, `TicketDetail`, and `HistoryEntry` (T014).
//!
//! These are the domain shapes. Wire shapes (with the requester's display name joined in)
//! live in [`crate::api::dto`].

use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::role::UserRole;
use super::status::{TicketPriority, TicketStatus};

/// A user as the API exposes it. Never carries `password_hash`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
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

/// A purchase request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ticket {
    /// Stable identifier.
    pub id: Uuid,
    /// What to buy, e.g. `Lego Star Wars`.
    pub item_name: String,
    /// Price in whole rupiah.
    pub price_idr: i64,
    /// Urgency label.
    pub priority: TicketPriority,
    /// The requester's justification.
    pub reason: String,
    /// The Admin's reason when rejected; `None` otherwise.
    pub rejection_reason: Option<String>,
    /// The owning requester.
    pub requester_id: Uuid,
    /// Current lifecycle status.
    pub status: TicketStatus,
    /// Creation time (UTC).
    pub created_at: DateTime<Utc>,
    /// Last modification time (UTC).
    pub updated_at: DateTime<Utc>,
}

/// An immutable record of one applied status change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    /// Stable identifier.
    pub id: Uuid,
    /// The ticket this entry belongs to.
    pub ticket_id: Uuid,
    /// Previous status; `None` marks the creation entry.
    pub from_status: Option<TicketStatus>,
    /// Resulting status.
    pub to_status: TicketStatus,
    /// Who performed the change.
    pub actor_id: Uuid,
    /// Free-text note, such as a rejection reason.
    pub note: Option<String>,
    /// When it happened (UTC).
    pub created_at: DateTime<Utc>,
}
