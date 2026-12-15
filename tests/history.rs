//! T049 — the audit trail is complete, ordered, and unchanged by refusals (FR-016, SC-005).
//!
//! Every applied status change leaves one entry carrying the previous status, the new status,
//! the actor, and the time. A refused change leaves nothing behind.

mod common;

use serde_json::{Value, json};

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

async fn detail(app: &common::TestApp, token: &str, id: &str) -> Value {
    let (status, body) = app.get(&format!("/api/v1/tickets/{id}"), Some(token)).await;
    assert_eq!(status, 200, "{body}");
    body
}

/// Render history as `(from, to, actor)` triples for readable assertions.
fn steps(detail: &Value) -> Vec<(String, String, String)> {
    detail["history"]
        .as_array()
        .unwrap_or_else(|| panic!("no history: {detail}"))
        .iter()
        .map(|entry| {
            (
                entry["from_status"].as_str().unwrap_or("null").to_owned(),
                entry["to_status"].as_str().unwrap_or("?").to_owned(),
                entry["actor"]["display_name"]
                    .as_str()
                    .unwrap_or("?")
                    .to_owned(),
            )
        })
        .collect()
}

#[tokio::test]
async fn creation_records_exactly_one_entry() {
    let Some(app) = common::app().await else {
        return;
    };

    let bob = app.token_for("bob").await;
    let id = create_pending(&app, &bob).await;

    let body = detail(&app, &bob, &id).await;

    assert_eq!(
        steps(&body),
        vec![("null".into(), "PENDING".into(), "Bob".into())]
    );

    let entry = &body["history"][0];
    assert!(entry["id"].is_string(), "{body}");
    assert!(entry["created_at"].is_string(), "{body}");
    assert!(entry["note"].is_null(), "{body}");
}

#[tokio::test]
async fn a_full_walk_records_four_entries_in_order() {
    let Some(app) = common::app().await else {
        return;
    };

    let admin = app.token_for("admin").await;
    let bob = app.token_for("bob").await;
    let id = create_pending(&app, &bob).await;

    for action in ["approve", "start-purchase", "complete"] {
        let (code, body) = app
            .post_empty(&format!("/api/v1/tickets/{id}/{action}"), Some(&admin))
            .await;
        assert_eq!(code, 200, "{action} -> {body}");
    }

    let body = detail(&app, &bob, &id).await;

    assert_eq!(
        steps(&body),
        vec![
            ("null".into(), "PENDING".into(), "Bob".into()),
            ("PENDING".into(), "APPROVED".into(), "Dad".into()),
            ("APPROVED".into(), "IN_PROGRESS".into(), "Dad".into()),
            ("IN_PROGRESS".into(), "COMPLETED".into(), "Dad".into()),
        ],
        "{body}"
    );
}

#[tokio::test]
async fn entries_are_ordered_oldest_first() {
    let Some(app) = common::app().await else {
        return;
    };

    let admin = app.token_for("admin").await;
    let bob = app.token_for("bob").await;
    let id = create_pending(&app, &bob).await;

    for action in ["approve", "start-purchase", "complete"] {
        let (code, _) = app
            .post_empty(&format!("/api/v1/tickets/{id}/{action}"), Some(&admin))
            .await;
        assert_eq!(code, 200);
    }

    let body = detail(&app, &bob, &id).await;
    let timestamps: Vec<String> = body["history"]
        .as_array()
        .expect("history")
        .iter()
        .map(|entry| entry["created_at"].as_str().unwrap_or("?").to_owned())
        .collect();

    let mut sorted = timestamps.clone();
    sorted.sort();
    assert_eq!(
        timestamps, sorted,
        "history must be chronological: {timestamps:?}"
    );
}

#[tokio::test]
async fn a_rejection_note_carries_the_reason() {
    let Some(app) = common::app().await else {
        return;
    };

    let admin = app.token_for("admin").await;
    let bob = app.token_for("bob").await;
    let id = create_pending(&app, &bob).await;

    let (code, _) = app
        .post_json(
            &format!("/api/v1/tickets/{id}/reject"),
            Some(&admin),
            json!({ "reason": "Not this month." }),
        )
        .await;
    assert_eq!(code, 200);

    let body = detail(&app, &bob, &id).await;
    let history = body["history"].as_array().expect("history");

    assert_eq!(history.len(), 2, "{body}");
    assert_eq!(history[1]["note"], "Not this month.", "{body}");
    assert_eq!(history[1]["actor"]["display_name"], "Dad");
    assert!(history[0]["note"].is_null(), "{body}");
}

#[tokio::test]
async fn refused_transitions_add_nothing() {
    let Some(app) = common::app().await else {
        return;
    };

    let admin = app.token_for("admin").await;
    let bob = app.token_for("bob").await;
    let id = create_pending(&app, &bob).await;

    let before = detail(&app, &bob, &id).await;

    // Illegal from PENDING: purchase, complete. Illegal while unowned by the actor: cancel.
    let attempts: [(&str, Option<Value>); 3] = [
        ("start-purchase", None),
        ("complete", None),
        ("cancel", None),
    ];

    for (action, payload) in attempts {
        let (code, _) = match payload {
            Some(body) => {
                app.post_json(
                    &format!("/api/v1/tickets/{id}/{action}"),
                    Some(&admin),
                    body,
                )
                .await
            }
            None => {
                app.post_empty(&format!("/api/v1/tickets/{id}/{action}"), Some(&admin))
                    .await
            }
        };

        assert!(code == 409 || code == 404, "{action} -> {code}");
    }

    let after = detail(&app, &bob, &id).await;
    assert_eq!(
        after["history"].as_array().map(Vec::len),
        before["history"].as_array().map(Vec::len),
        "refusals must not write history"
    );
    assert_eq!(after["status"], "PENDING");
}

#[tokio::test]
async fn concurrent_approvals_produce_one_winner_and_one_history_row() {
    let Some(app) = common::app().await else {
        return;
    };

    let admin = app.token_for("admin").await;
    let bob = app.token_for("bob").await;
    let id = create_pending(&app, &bob).await;

    let path = format!("/api/v1/tickets/{id}/approve");

    // Two simultaneous decisions on the same pending ticket.
    let (first, second) = tokio::join!(
        app.post_empty(&path, Some(&admin)),
        app.post_empty(&path, Some(&admin)),
    );

    let codes = [first.0, second.0];
    let winners = codes.iter().filter(|code| **code == 200).count();
    let losers = codes.iter().filter(|code| **code == 409).count();

    assert_eq!(winners, 1, "exactly one approval may win: {codes:?}");
    assert_eq!(losers, 1, "the other must be refused: {codes:?}");

    let body = detail(&app, &bob, &id).await;
    assert_eq!(body["status"], "APPROVED");
    assert_eq!(
        body["history"].as_array().map(Vec::len),
        Some(2),
        "the losing request must not add a history row: {body}"
    );
}

#[tokio::test]
async fn the_actor_is_recorded_for_each_change() {
    let Some(app) = common::app().await else {
        return;
    };

    let admin = app.token_for("admin").await;
    let bob = app.token_for("bob").await;
    let id = create_pending(&app, &bob).await;

    let (code, _) = app
        .post_empty(&format!("/api/v1/tickets/{id}/approve"), Some(&admin))
        .await;
    assert_eq!(code, 200);

    // The owner cancels nothing here, but reads the Admin's action.
    let body = detail(&app, &bob, &id).await;
    let history = body["history"].as_array().expect("history");

    assert_eq!(history[0]["actor"]["display_name"], "Bob");
    assert_eq!(history[1]["actor"]["display_name"], "Dad");
    assert_ne!(history[0]["actor"]["id"], history[1]["actor"]["id"]);
}
