//! T023 — the transition table is exhaustive and correct.
//!
//! 6 statuses × 5 actions = 30 pairs. Exactly 5 are allowed; the other 25 must be refused.
//! This is the oracle from `contracts/api.md` (full transition matrix).

use hello_axum::domain::status::{Action, TicketStatus};
use hello_axum::domain::transition::{is_terminal, next_status};

/// The five allowed pairs, quoted from `contracts/api.md`.
const ALLOWED: [(TicketStatus, Action, TicketStatus); 5] = [
    (
        TicketStatus::Pending,
        Action::Approve,
        TicketStatus::Approved,
    ),
    (
        TicketStatus::Pending,
        Action::Reject,
        TicketStatus::Rejected,
    ),
    (
        TicketStatus::Pending,
        Action::Cancel,
        TicketStatus::Cancelled,
    ),
    (
        TicketStatus::Approved,
        Action::StartPurchase,
        TicketStatus::InProgress,
    ),
    (
        TicketStatus::InProgress,
        Action::Complete,
        TicketStatus::Completed,
    ),
];

/// Every `(status, action)` pair, in a fixed order.
fn all_pairs() -> Vec<(TicketStatus, Action)> {
    TicketStatus::ALL
        .into_iter()
        .flat_map(|status| Action::ALL.into_iter().map(move |action| (status, action)))
        .collect()
}

#[test]
fn table_has_exactly_thirty_pairs() {
    assert_eq!(TicketStatus::ALL.len(), 6);
    assert_eq!(Action::ALL.len(), 5);
    assert_eq!(all_pairs().len(), 30);
}

#[test]
fn every_valid_transition_is_allowed() {
    for (from, action, expected) in ALLOWED {
        let actual = next_status(from, action)
            .unwrap_or_else(|err| panic!("{from} + {action} must be allowed, got {err}"));

        assert_eq!(actual, expected, "{from} + {action}");
    }
}

#[test]
fn every_invalid_transition_is_refused() {
    let allowed: Vec<(TicketStatus, Action)> = ALLOWED
        .iter()
        .map(|(from, action, _)| (*from, *action))
        .collect();

    let mut refused = 0usize;

    for (status, action) in all_pairs() {
        if allowed.contains(&(status, action)) {
            continue;
        }

        let err =
            next_status(status, action).expect_err(&format!("{status} + {action} must be refused"));

        assert_eq!(err.current, status);
        assert_eq!(err.action, action);
        assert!(
            err.message().contains(status.as_str()),
            "message must name the current status: {}",
            err.message()
        );
        assert!(
            err.message().contains(action.as_str()),
            "message must name the action: {}",
            err.message()
        );

        refused += 1;
    }

    assert_eq!(refused, 25, "exactly 25 pairs must be refused");
}

#[test]
fn terminal_statuses_admit_nothing() {
    let terminals = [
        TicketStatus::Completed,
        TicketStatus::Rejected,
        TicketStatus::Cancelled,
    ];

    for status in terminals {
        assert!(is_terminal(status), "{status} is terminal");

        for action in Action::ALL {
            assert!(
                next_status(status, action).is_err(),
                "{status} + {action} must be refused"
            );
        }
    }
}

#[test]
fn non_terminal_statuses_are_not_terminal() {
    for status in [
        TicketStatus::Pending,
        TicketStatus::Approved,
        TicketStatus::InProgress,
    ] {
        assert!(!is_terminal(status), "{status} is not terminal");
    }
}

#[test]
fn creation_reaches_pending_not_a_transition() {
    // `PENDING` is the starting status; no action produces it (FR-005).
    for (status, action) in all_pairs() {
        if let Ok(target) = next_status(status, action) {
            assert_ne!(
                target,
                TicketStatus::Pending,
                "{status} + {action} must not yield PENDING"
            );
        }
    }
}
