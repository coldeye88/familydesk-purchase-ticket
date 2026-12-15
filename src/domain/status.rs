//! `TicketStatus`, `TicketPriority`, and `Action` (T014).

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// Where a ticket is in its lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[sqlx(type_name = "ticket_status", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TicketStatus {
    /// Waiting for the Admin's decision. The only non-terminal state that cancels.
    Pending,
    /// The Admin agreed; the item has not been bought yet.
    Approved,
    /// The Admin refused. A rejection reason is mandatory.
    Rejected,
    /// The requester withdrew it before a decision.
    Cancelled,
    /// The Admin is buying the item.
    InProgress,
    /// Handed over. Nothing further may happen.
    Completed,
}

impl TicketStatus {
    /// The wire and database representation.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "PENDING",
            Self::Approved => "APPROVED",
            Self::Rejected => "REJECTED",
            Self::Cancelled => "CANCELLED",
            Self::InProgress => "IN_PROGRESS",
            Self::Completed => "COMPLETED",
        }
    }

    /// Every status, in lifecycle order. Used as the exhaustive test oracle.
    pub const ALL: [Self; 6] = [
        Self::Pending,
        Self::Approved,
        Self::InProgress,
        Self::Completed,
        Self::Rejected,
        Self::Cancelled,
    ];

    /// Terminal statuses admit no action at all.
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Rejected | Self::Cancelled)
    }
}

impl fmt::Display for TicketStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for TicketStatus {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|status| status.as_str().eq_ignore_ascii_case(s))
            .ok_or_else(|| format!("unknown ticket status `{s}`"))
    }
}

/// How urgently a ticket should be handled. A label only — it does not reorder any queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[sqlx(type_name = "ticket_priority", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TicketPriority {
    /// Nice to have.
    Low,
    /// The default.
    Medium,
    /// Wanted soon.
    High,
}

impl TicketPriority {
    /// The wire and database representation.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Low => "LOW",
            Self::Medium => "MEDIUM",
            Self::High => "HIGH",
        }
    }

    /// Every priority, used by validators.
    pub const ALL: [Self; 3] = [Self::Low, Self::Medium, Self::High];
}

impl fmt::Display for TicketPriority {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for TicketPriority {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|priority| priority.as_str().eq_ignore_ascii_case(s))
            .ok_or_else(|| format!("unknown ticket priority `{s}`"))
    }
}

/// A lifecycle action a caller may attempt on a ticket.
///
/// The allowed `(status, action)` pairs live only in [`super::transition`] (FR-010).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Action {
    /// Admin agrees to the purchase.
    Approve,
    /// Admin refuses, with a mandatory reason.
    Reject,
    /// Admin starts buying the item.
    StartPurchase,
    /// Admin marks the item handed over.
    Complete,
    /// The owning requester withdraws a pending request.
    Cancel,
}

impl Action {
    /// The wire and route representation.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::Reject => "reject",
            Self::StartPurchase => "start-purchase",
            Self::Complete => "complete",
            Self::Cancel => "cancel",
        }
    }

    /// Every action, used as the exhaustive test oracle.
    pub const ALL: [Self; 5] = [
        Self::Approve,
        Self::Reject,
        Self::StartPurchase,
        Self::Complete,
        Self::Cancel,
    ];

    /// Whether only an Admin may perform this action.
    pub const fn is_admin_only(self) -> bool {
        !matches!(self, Self::Cancel)
    }
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
