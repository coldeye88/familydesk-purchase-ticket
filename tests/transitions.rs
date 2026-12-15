//! T023 — the transition table is exhaustive and correct.
//!
//! 6 statuses × 5 actions = 30 pairs. Exactly 5 are allowed; the other 25 must be refused.
//! This is the oracle from `contracts/api.md` (full transition matrix).
//!
//! T032 adds the HTTP-level half: the same table enforced end to end, with refusals
//! proven to change nothing.

mod common;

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

// ===========================================================================
// T032 — the same table, enforced end to end over HTTP
// ===========================================================================

use serde_json::json;

/// Create a ticket as `bob` and return its id.
async fn create_pending(app: &common::TestApp, token: &str) -> String {
    let (status, body) = app
        .post_json(
            "/api/v1/tickets",
            Some(token),
            json!({
                "item_name": "Lego Star Wars",
                "price_idr": 450_000,
                "priority": "MEDIUM",
                "reason": "Birthday gift",
            }),
        )
        .await;

    assert_eq!(status, 201, "{body}");
    body["id"].as_str().expect("id").to_owned()
}

/// Read `(status, history length)` for a ticket.
async fn snapshot(app: &common::TestApp, token: &str, id: &str) -> (String, usize) {
    let (code, body) = app.get(&format!("/api/v1/tickets/{id}"), Some(token)).await;
    assert_eq!(code, 200, "{body}");

    (
        body["status"].as_str().unwrap_or("MISSING").to_owned(),
        body["history"].as_array().map(Vec::len).unwrap_or(0),
    )
}

/// Put a ticket directly into `status`, bypassing the API.
///
/// Used only to reach states that later phases create through their own endpoints.
async fn force_status(app: &common::TestApp, id: &str, status: &str) {
    let ticket_id = uuid::Uuid::parse_str(id).expect("uuid");
    let rejection_reason = (status == "REJECTED").then_some("forced for the test");

    sqlx::query(
        "UPDATE tickets
            SET status = $1::ticket_status, rejection_reason = $2
          WHERE id = $3",
    )
    .bind(status)
    .bind(rejection_reason)
    .bind(ticket_id)
    .execute(&app.pool)
    .await
    .expect("force status");
}

#[tokio::test]
async fn approve_moves_pending_to_approved_and_records_history() {
    let Some(app) = common::app().await else {
        return;
    };

    let admin = app.token_for("admin").await;
    let bob = app.token_for("bob").await;
    let id = create_pending(&app, &bob).await;

    let (status, body) = app
        .post_empty(&format!("/api/v1/tickets/{id}/approve"), Some(&admin))
        .await;

    assert_eq!(status, 200, "{body}");
    assert_eq!(body["status"], "APPROVED");
    assert_eq!(body["history"].as_array().map(Vec::len), Some(2), "{body}");

    let last = &body["history"][1];
    assert_eq!(last["from_status"], "PENDING");
    assert_eq!(last["to_status"], "APPROVED");
    assert_eq!(last["actor"]["display_name"], "Dad");
}

#[tokio::test]
async fn approve_is_refused_from_every_other_status() {
    let Some(app) = common::app().await else {
        return;
    };

    let admin = app.token_for("admin").await;
    let bob = app.token_for("bob").await;

    for status in [
        "APPROVED",
        "IN_PROGRESS",
        "COMPLETED",
        "REJECTED",
        "CANCELLED",
    ] {
        let id = create_pending(&app, &bob).await;
        force_status(&app, &id, status).await;

        let before = snapshot(&app, &bob, &id).await;
        assert_eq!(before.0, status);

        let (code, body) = app
            .post_empty(&format!("/api/v1/tickets/{id}/approve"), Some(&admin))
            .await;

        assert_eq!(code, 409, "{status} -> {body}");
        assert_eq!(body["error"]["code"], "INVALID_TRANSITION", "{body}");

        let after = snapshot(&app, &bob, &id).await;
        assert_eq!(after.0, status, "{status} must be unchanged");
        assert_eq!(after.1, before.1, "{status}: history must be unchanged");
    }
}

#[tokio::test]
async fn reject_moves_pending_to_rejected_and_stores_the_reason() {
    let Some(app) = common::app().await else {
        return;
    };

    let admin = app.token_for("admin").await;
    let bob = app.token_for("bob").await;
    let id = create_pending(&app, &bob).await;

    let (status, body) = app
        .post_json(
            &format!("/api/v1/tickets/{id}/reject"),
            Some(&admin),
            json!({ "reason": "Not this month." }),
        )
        .await;

    assert_eq!(status, 200, "{body}");
    assert_eq!(body["status"], "REJECTED");
    assert_eq!(body["rejection_reason"], "Not this month.");
    assert_eq!(body["history"].as_array().map(Vec::len), Some(2), "{body}");
    assert_eq!(body["history"][1]["note"], "Not this month.");

    // The owner can read the reason.
    let (code, owner_view) = app.get(&format!("/api/v1/tickets/{id}"), Some(&bob)).await;
    assert_eq!(code, 200, "{owner_view}");
    assert_eq!(owner_view["rejection_reason"], "Not this month.");
}

#[tokio::test]
async fn reject_is_refused_from_every_other_status() {
    let Some(app) = common::app().await else {
        return;
    };

    let admin = app.token_for("admin").await;
    let bob = app.token_for("bob").await;

    for status in [
        "APPROVED",
        "IN_PROGRESS",
        "COMPLETED",
        "REJECTED",
        "CANCELLED",
    ] {
        let id = create_pending(&app, &bob).await;
        force_status(&app, &id, status).await;
        let before = snapshot(&app, &bob, &id).await;

        let (code, body) = app
            .post_json(
                &format!("/api/v1/tickets/{id}/reject"),
                Some(&admin),
                json!({ "reason": "No." }),
            )
            .await;

        assert_eq!(code, 409, "{status} -> {body}");
        assert_eq!(body["error"]["code"], "INVALID_TRANSITION", "{body}");

        let after = snapshot(&app, &bob, &id).await;
        assert_eq!(after.0, status);
        assert_eq!(after.1, before.1);
    }
}

#[tokio::test]
async fn terminal_states_refuse_every_new_action() {
    let Some(app) = common::app().await else {
        return;
    };

    let admin = app.token_for("admin").await;
    let bob = app.token_for("bob").await;

    for terminal in ["COMPLETED", "REJECTED", "CANCELLED"] {
        for action in ["approve", "reject"] {
            let id = create_pending(&app, &bob).await;
            force_status(&app, &id, terminal).await;

            let (code, body) = app
                .post_json(
                    &format!("/api/v1/tickets/{id}/{action}"),
                    Some(&admin),
                    json!({ "reason": "No." }),
                )
                .await;

            assert_eq!(code, 409, "{terminal} + {action} -> {body}");
        }
    }
}

// ===========================================================================
// T040 — the purchase and completion steps (FR-010, FR-013)
// ===========================================================================

#[tokio::test]
async fn the_happy_path_walks_pending_approved_in_progress_completed() {
    let Some(app) = common::app().await else {
        return;
    };

    let admin = app.token_for("admin").await;
    let bob = app.token_for("bob").await;
    let id = create_pending(&app, &bob).await;

    for (action, expected, history_len) in [
        ("approve", "APPROVED", 2),
        ("start-purchase", "IN_PROGRESS", 3),
        ("complete", "COMPLETED", 4),
    ] {
        let (code, body) = app
            .post_empty(&format!("/api/v1/tickets/{id}/{action}"), Some(&admin))
            .await;

        assert_eq!(code, 200, "{action} -> {body}");
        assert_eq!(body["status"], expected, "{action}");
        assert_eq!(
            body["history"].as_array().map(Vec::len),
            Some(history_len),
            "{action}: {body}"
        );
    }

    let (_, view) = app.get(&format!("/api/v1/tickets/{id}"), Some(&bob)).await;
    let history = view["history"].as_array().expect("history");

    let steps: Vec<(&str, &str)> = history
        .iter()
        .map(|entry| {
            (
                entry["from_status"].as_str().unwrap_or("null"),
                entry["to_status"].as_str().unwrap_or("?"),
            )
        })
        .collect();

    assert_eq!(
        steps,
        vec![
            ("null", "PENDING"),
            ("PENDING", "APPROVED"),
            ("APPROVED", "IN_PROGRESS"),
            ("IN_PROGRESS", "COMPLETED"),
        ],
        "{view}"
    );
}

#[tokio::test]
async fn start_purchase_is_refused_from_every_other_status() {
    let Some(app) = common::app().await else {
        return;
    };

    let admin = app.token_for("admin").await;
    let bob = app.token_for("bob").await;

    for status in [
        "PENDING",
        "IN_PROGRESS",
        "COMPLETED",
        "REJECTED",
        "CANCELLED",
    ] {
        let id = create_pending(&app, &bob).await;
        if status != "PENDING" {
            force_status(&app, &id, status).await;
        }
        let before = snapshot(&app, &bob, &id).await;

        let (code, body) = app
            .post_empty(
                &format!("/api/v1/tickets/{id}/start-purchase"),
                Some(&admin),
            )
            .await;

        assert_eq!(code, 409, "{status} -> {body}");
        assert_eq!(body["error"]["code"], "INVALID_TRANSITION", "{body}");

        let after = snapshot(&app, &bob, &id).await;
        assert_eq!(after.0, status, "{status} must be unchanged");
        assert_eq!(after.1, before.1, "{status}: history must be unchanged");
    }
}

#[tokio::test]
async fn complete_is_refused_from_every_other_status() {
    let Some(app) = common::app().await else {
        return;
    };

    let admin = app.token_for("admin").await;
    let bob = app.token_for("bob").await;

    for status in ["PENDING", "APPROVED", "COMPLETED", "REJECTED", "CANCELLED"] {
        let id = create_pending(&app, &bob).await;
        if status != "PENDING" {
            force_status(&app, &id, status).await;
        }
        let before = snapshot(&app, &bob, &id).await;

        let (code, body) = app
            .post_empty(&format!("/api/v1/tickets/{id}/complete"), Some(&admin))
            .await;

        assert_eq!(code, 409, "{status} -> {body}");
        assert_eq!(body["error"]["code"], "INVALID_TRANSITION", "{body}");

        let after = snapshot(&app, &bob, &id).await;
        assert_eq!(after.0, status, "{status} must be unchanged");
        assert_eq!(after.1, before.1, "{status}: history must be unchanged");
    }
}

#[tokio::test]
async fn a_completed_ticket_accepts_nothing_further() {
    let Some(app) = common::app().await else {
        return;
    };

    let admin = app.token_for("admin").await;
    let bob = app.token_for("bob").await;
    let id = create_pending(&app, &bob).await;

    // Drive it all the way to COMPLETED through the legal steps.
    for action in ["approve", "start-purchase", "complete"] {
        let (code, body) = app
            .post_empty(&format!("/api/v1/tickets/{id}/{action}"), Some(&admin))
            .await;
        assert_eq!(code, 200, "{action} -> {body}");
    }

    let before = snapshot(&app, &bob, &id).await;
    assert_eq!(before.0, "COMPLETED");

    for action in ["approve", "reject", "start-purchase", "complete"] {
        let (code, body) = app
            .post_json(
                &format!("/api/v1/tickets/{id}/{action}"),
                Some(&admin),
                json!({ "reason": "No." }),
            )
            .await;

        assert_eq!(code, 409, "COMPLETED + {action} -> {body}");
        assert_eq!(body["error"]["code"], "INVALID_TRANSITION", "{body}");
    }

    let after = snapshot(&app, &bob, &id).await;
    assert_eq!(after, before, "a terminal ticket must not change");
}

// ===========================================================================
// T045 — the owner withdraws a pending ticket (FR-014)
// ===========================================================================

#[tokio::test]
async fn the_owner_cancels_a_pending_ticket() {
    let Some(app) = common::app().await else {
        return;
    };

    let bob = app.token_for("bob").await;
    let id = create_pending(&app, &bob).await;

    let (code, body) = app
        .post_empty(&format!("/api/v1/tickets/{id}/cancel"), Some(&bob))
        .await;

    assert_eq!(code, 200, "{body}");
    assert_eq!(body["status"], "CANCELLED");
    assert_eq!(body["history"].as_array().map(Vec::len), Some(2), "{body}");
    assert_eq!(body["history"][1]["from_status"], "PENDING");
    assert_eq!(body["history"][1]["to_status"], "CANCELLED");
    assert_eq!(body["history"][1]["actor"]["display_name"], "Bob");
}

#[tokio::test]
async fn cancel_is_refused_from_every_other_status() {
    let Some(app) = common::app().await else {
        return;
    };

    let bob = app.token_for("bob").await;

    for status in [
        "APPROVED",
        "IN_PROGRESS",
        "COMPLETED",
        "REJECTED",
        "CANCELLED",
    ] {
        let id = create_pending(&app, &bob).await;
        force_status(&app, &id, status).await;
        let before = snapshot(&app, &bob, &id).await;

        let (code, body) = app
            .post_empty(&format!("/api/v1/tickets/{id}/cancel"), Some(&bob))
            .await;

        assert_eq!(code, 409, "{status} -> {body}");
        assert_eq!(body["error"]["code"], "INVALID_TRANSITION", "{body}");

        let after = snapshot(&app, &bob, &id).await;
        assert_eq!(after.0, status, "{status} must be unchanged");
        assert_eq!(after.1, before.1, "{status}: history must be unchanged");
    }
}

#[tokio::test]
async fn cancelling_twice_is_refused_the_second_time() {
    let Some(app) = common::app().await else {
        return;
    };

    let bob = app.token_for("bob").await;
    let id = create_pending(&app, &bob).await;

    let (first, body) = app
        .post_empty(&format!("/api/v1/tickets/{id}/cancel"), Some(&bob))
        .await;
    assert_eq!(first, 200, "{body}");

    let before = snapshot(&app, &bob, &id).await;

    let (second, body) = app
        .post_empty(&format!("/api/v1/tickets/{id}/cancel"), Some(&bob))
        .await;
    assert_eq!(second, 409, "{body}");
    assert_eq!(body["error"]["code"], "INVALID_TRANSITION");

    assert_eq!(snapshot(&app, &bob, &id).await, before);
}

#[tokio::test]
async fn a_cancelled_ticket_blocks_every_admin_action() {
    let Some(app) = common::app().await else {
        return;
    };

    let admin = app.token_for("admin").await;
    let bob = app.token_for("bob").await;
    let id = create_pending(&app, &bob).await;

    let (code, _) = app
        .post_empty(&format!("/api/v1/tickets/{id}/cancel"), Some(&bob))
        .await;
    assert_eq!(code, 200);

    let before = snapshot(&app, &bob, &id).await;

    for action in ["approve", "reject", "start-purchase", "complete"] {
        let (code, body) = app
            .post_json(
                &format!("/api/v1/tickets/{id}/{action}"),
                Some(&admin),
                json!({ "reason": "No." }),
            )
            .await;

        assert_eq!(code, 409, "CANCELLED + {action} -> {body}");
    }

    assert_eq!(snapshot(&app, &bob, &id).await, before);
}
