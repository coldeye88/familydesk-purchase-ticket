//! **The single authoritative transition table** (T015, FR-010, FR-011).
//!
//! ```text
//! Pending    + Approve       -> Approved
//! Pending    + Reject        -> Rejected
//! Pending    + Cancel        -> Cancelled
//! Approved   + StartPurchase -> InProgress
//! InProgress + Complete      -> Completed
//! ```
//!
//! Every other `(status, action)` pair is refused. No other module may contain this mapping.
//! Persistence applies the result with a compare-and-swap guard, so a refusal changes
//! nothing (see `db::tickets::apply_transition`).

use std::fmt;

use super::status::{Action, TicketStatus};

/// A refused transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransitionError {
    /// The status the ticket is actually in.
    pub current: TicketStatus,
    /// The action that was refused.
    pub action: Action,
}

impl TransitionError {
    /// A clear, user-facing explanation naming both sides of the refused change.
    pub fn message(&self) -> String {
        let hint = match self.current {
            TicketStatus::Pending => {
                "only an Admin decision or the owner's cancellation is allowed"
            }
            TicketStatus::Approved => "only starting the purchase is allowed",
            TicketStatus::InProgress => "only completing the ticket is allowed",
            TicketStatus::Completed | TicketStatus::Rejected | TicketStatus::Cancelled => {
                "the ticket is in a terminal state"
            }
        };

        format!(
            "Ticket is {}; `{}` is not allowed ({hint}).",
            self.current, self.action
        )
    }
}

impl fmt::Display for TransitionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for TransitionError {}

/// Resolve `action` against `current`.
///
/// Returns the resulting status, or a [`TransitionError`] when the pair is not in the table.
/// This function is pure: it never touches the database.
pub fn next_status(current: TicketStatus, action: Action) -> Result<TicketStatus, TransitionError> {
    use TicketStatus::{Approved, Completed, InProgress, Pending, Rejected};

    match (current, action) {
        (Pending, Action::Approve) => Ok(Approved),
        (Pending, Action::Reject) => Ok(Rejected),
        (Pending, Action::Cancel) => Ok(TicketStatus::Cancelled),
        (Approved, Action::StartPurchase) => Ok(InProgress),
        (InProgress, Action::Complete) => Ok(Completed),

        (current, action) => Err(TransitionError { current, action }),
    }
}

/// Whether a status admits no further action.
pub const fn is_terminal(status: TicketStatus) -> bool {
    status.is_terminal()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exactly_five_pairs_are_allowed() {
        let allowed: Vec<_> = TicketStatus::ALL
            .into_iter()
            .flat_map(|status| Action::ALL.into_iter().map(move |action| (status, action)))
            .filter(|(status, action)| next_status(*status, *action).is_ok())
            .collect();

        assert_eq!(allowed.len(), 5, "table changed: {allowed:?}");
    }

    #[test]
    fn terminal_statuses_admit_nothing() {
        for status in [
            TicketStatus::Completed,
            TicketStatus::Rejected,
            TicketStatus::Cancelled,
        ] {
            assert!(is_terminal(status));
            for action in Action::ALL {
                assert!(next_status(status, action).is_err());
            }
        }
    }
}
