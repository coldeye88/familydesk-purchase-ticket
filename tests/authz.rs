//! T025 — role scoping and cross-user isolation.
//!
//! A requester must never see another requester's ticket, and must get `404` (not `403`) so
//! the existence of other tickets leaks nothing.

mod common;

use serde_json::json;

/// Create a ticket as `bob` and return its id.
async fn create_ticket(app: &common::TestApp, token: &str, item: &str) -> String {
    let (status, body) = app
        .post_json(
            "/api/v1/tickets",
            Some(token),
            json!({
                "item_name": item,
                "price_idr": 450_000,
                "priority": "MEDIUM",
                "reason": "Birthday gift",
            }),
        )
        .await;

    assert_eq!(status, 201, "{body}");
    body["id"]
        .as_str()
        .unwrap_or_else(|| panic!("no id in {body}"))
        .to_owned()
}

#[tokio::test]
async fn owner_can_read_their_own_ticket() {
    let Some(app) = common::app().await else {
        return;
    };

    let bob = app.token_for("bob").await;
    let id = create_ticket(&app, &bob, "Lego Star Wars").await;

    let (status, body) = app.get(&format!("/api/v1/tickets/{id}"), Some(&bob)).await;

    assert_eq!(status, 200, "{body}");
    assert_eq!(body["id"], id);
    assert_eq!(body["item_name"], "Lego Star Wars");
    assert_eq!(body["price_idr"], 450_000);
    assert_eq!(body["status"], "PENDING");
    assert_eq!(body["requester"]["display_name"], "Bob");
    assert_eq!(body["reason"], "Birthday gift");
}

#[tokio::test]
async fn requester_cannot_read_another_requesters_ticket() {
    let Some(app) = common::app().await else {
        return;
    };

    let bob = app.token_for("bob").await;
    let alice = app.token_for("alice").await;
    let id = create_ticket(&app, &bob, "Secret present").await;

    let (status, body) = app
        .get(&format!("/api/v1/tickets/{id}"), Some(&alice))
        .await;

    // 404, never 403 — the ticket's existence must not be disclosed.
    assert_eq!(status, 404, "{body}");
    assert_eq!(body["error"]["code"], "NOT_FOUND");
    assert!(
        !body.to_string().contains("Secret present"),
        "response leaked content: {body}"
    );
}

#[tokio::test]
async fn admin_can_read_any_ticket() {
    let Some(app) = common::app().await else {
        return;
    };

    let bob = app.token_for("bob").await;
    let admin = app.token_for("admin").await;
    let id = create_ticket(&app, &bob, "Lego Star Wars").await;

    let (status, body) = app
        .get(&format!("/api/v1/tickets/{id}"), Some(&admin))
        .await;

    assert_eq!(status, 200, "{body}");
    assert_eq!(body["requester"]["display_name"], "Bob");
}

#[tokio::test]
async fn requester_list_excludes_other_requesters_tickets() {
    let Some(app) = common::app().await else {
        return;
    };

    let bob = app.token_for("bob").await;
    let alice = app.token_for("alice").await;

    create_ticket(&app, &bob, "Bob one").await;
    create_ticket(&app, &bob, "Bob two").await;
    create_ticket(&app, &alice, "Alice one").await;

    let (status, bob_list) = app.get("/api/v1/tickets", Some(&bob)).await;
    assert_eq!(status, 200, "{bob_list}");
    assert_eq!(bob_list["meta"]["total"], 2, "{bob_list}");

    let rendered = bob_list.to_string();
    assert!(!rendered.contains("Alice one"), "leak: {rendered}");
    assert!(rendered.contains("Bob one"));
    assert!(rendered.contains("Bob two"));

    let (status, alice_list) = app.get("/api/v1/tickets", Some(&alice)).await;
    assert_eq!(status, 200, "{alice_list}");
    assert_eq!(alice_list["meta"]["total"], 1, "{alice_list}");
    assert!(!alice_list.to_string().contains("Bob one"));
}

#[tokio::test]
async fn admin_list_includes_every_requesters_tickets() {
    let Some(app) = common::app().await else {
        return;
    };

    let bob = app.token_for("bob").await;
    let alice = app.token_for("alice").await;
    let admin = app.token_for("admin").await;

    create_ticket(&app, &bob, "Bob one").await;
    create_ticket(&app, &alice, "Alice one").await;

    let (status, body) = app.get("/api/v1/tickets", Some(&admin)).await;

    assert_eq!(status, 200, "{body}");
    assert_eq!(body["meta"]["total"], 2, "{body}");

    let rendered = body.to_string();
    assert!(rendered.contains("Bob one"));
    assert!(rendered.contains("Alice one"));
}

#[tokio::test]
async fn requester_with_no_tickets_gets_an_empty_list() {
    let Some(app) = common::app().await else {
        return;
    };

    let alice = app.token_for("alice").await;
    let (status, body) = app.get("/api/v1/tickets", Some(&alice)).await;

    assert_eq!(status, 200, "{body}");
    assert_eq!(body["meta"]["total"], 0);
    assert_eq!(body["data"].as_array().map(Vec::len), Some(0));
}

#[tokio::test]
async fn requester_detailed_ticket_includes_history() {
    let Some(app) = common::app().await else {
        return;
    };

    let bob = app.token_for("bob").await;
    let id = create_ticket(&app, &bob, "Lego Star Wars").await;

    let (status, body) = app.get(&format!("/api/v1/tickets/{id}"), Some(&bob)).await;

    assert_eq!(status, 200, "{body}");

    let history = body["history"]
        .as_array()
        .unwrap_or_else(|| panic!("no history: {body}"));
    assert_eq!(history.len(), 1, "{body}");
    assert!(history[0]["from_status"].is_null(), "{body}");
    assert_eq!(history[0]["to_status"], "PENDING");
    assert_eq!(history[0]["actor"]["display_name"], "Bob");
}

// ===========================================================================
// T034 — requesters are denied every admin action (FR-012, FR-013)
// ===========================================================================

#[tokio::test]
async fn requester_cannot_approve() {
    let Some(app) = common::app().await else {
        return;
    };

    let bob = app.token_for("bob").await;
    let id = create_ticket(&app, &bob, "Lego Star Wars").await;

    let (status, body) = app
        .post_empty(&format!("/api/v1/tickets/{id}/approve"), Some(&bob))
        .await;

    assert_eq!(status, 403, "{body}");
    assert_eq!(body["error"]["code"], "FORBIDDEN");

    let (_, view) = app.get(&format!("/api/v1/tickets/{id}"), Some(&bob)).await;
    assert_eq!(view["status"], "PENDING", "status must not change");
    assert_eq!(view["history"].as_array().map(Vec::len), Some(1));
}

#[tokio::test]
async fn requester_cannot_reject() {
    let Some(app) = common::app().await else {
        return;
    };

    let bob = app.token_for("bob").await;
    let id = create_ticket(&app, &bob, "Lego Star Wars").await;

    let (status, body) = app
        .post_json(
            &format!("/api/v1/tickets/{id}/reject"),
            Some(&bob),
            json!({ "reason": "I changed my mind" }),
        )
        .await;

    assert_eq!(status, 403, "{body}");
    assert_eq!(body["error"]["code"], "FORBIDDEN");

    let (_, view) = app.get(&format!("/api/v1/tickets/{id}"), Some(&bob)).await;
    assert_eq!(view["status"], "PENDING");
    assert!(view["rejection_reason"].is_null(), "{view}");
}

#[tokio::test]
async fn requester_cannot_read_the_pending_queue() {
    let Some(app) = common::app().await else {
        return;
    };

    let bob = app.token_for("bob").await;
    create_ticket(&app, &bob, "Lego Star Wars").await;

    let (status, body) = app.get("/api/v1/tickets/pending", Some(&bob)).await;

    assert_eq!(status, 403, "{body}");
    assert_eq!(body["error"]["code"], "FORBIDDEN");
}

#[tokio::test]
async fn admin_can_approve_and_see_the_pending_queue() {
    let Some(app) = common::app().await else {
        return;
    };

    let bob = app.token_for("bob").await;
    let alice = app.token_for("alice").await;
    let admin = app.token_for("admin").await;

    let first = create_ticket(&app, &bob, "Bob item").await;
    create_ticket(&app, &alice, "Alice item").await;

    let (status, queue) = app.get("/api/v1/tickets/pending", Some(&admin)).await;
    assert_eq!(status, 200, "{queue}");
    assert_eq!(queue["meta"]["total"], 2, "{queue}");

    let (code, body) = app
        .post_empty(&format!("/api/v1/tickets/{first}/approve"), Some(&admin))
        .await;
    assert_eq!(code, 200, "{body}");
    assert_eq!(body["status"], "APPROVED");

    // Approved tickets leave the pending queue.
    let (_, queue) = app.get("/api/v1/tickets/pending", Some(&admin)).await;
    assert_eq!(queue["meta"]["total"], 1, "{queue}");
    assert!(
        !queue.to_string().contains("Bob item"),
        "approved ticket still pending: {queue}"
    );
}

#[tokio::test]
async fn pending_queue_ignores_a_status_filter() {
    let Some(app) = common::app().await else {
        return;
    };

    let bob = app.token_for("bob").await;
    let admin = app.token_for("admin").await;
    create_ticket(&app, &bob, "Lego Star Wars").await;

    let (status, body) = app
        .get("/api/v1/tickets/pending?status=APPROVED", Some(&admin))
        .await;

    assert_eq!(status, 200, "{body}");
    assert_eq!(body["meta"]["total"], 1, "must stay filtered to PENDING");
}

#[tokio::test]
async fn admin_acting_on_a_missing_ticket_gets_404() {
    let Some(app) = common::app().await else {
        return;
    };

    let admin = app.token_for("admin").await;
    let missing = uuid::Uuid::new_v4();

    let (status, body) = app
        .post_empty(&format!("/api/v1/tickets/{missing}/approve"), Some(&admin))
        .await;

    assert_eq!(status, 404, "{body}");
    assert_eq!(body["error"]["code"], "NOT_FOUND");
}

// ===========================================================================
// T041 — requesters are denied the purchase and completion steps (FR-013)
// ===========================================================================

#[tokio::test]
async fn requester_cannot_start_purchase_or_complete() {
    let Some(app) = common::app().await else {
        return;
    };

    let bob = app.token_for("bob").await;
    let admin = app.token_for("admin").await;
    let id = create_ticket(&app, &bob, "Lego Star Wars").await;

    // Move it to APPROVED so the only thing blocking the requester is the role check.
    let (code, body) = app
        .post_empty(&format!("/api/v1/tickets/{id}/approve"), Some(&admin))
        .await;
    assert_eq!(code, 200, "{body}");

    for action in ["start-purchase", "complete"] {
        let (status, response) = app
            .post_empty(&format!("/api/v1/tickets/{id}/{action}"), Some(&bob))
            .await;

        assert_eq!(status, 403, "{action} -> {response}");
        assert_eq!(response["error"]["code"], "FORBIDDEN", "{response}");
    }

    let (_, view) = app.get(&format!("/api/v1/tickets/{id}"), Some(&bob)).await;
    assert_eq!(view["status"], "APPROVED", "status must not change");
    assert_eq!(view["history"].as_array().map(Vec::len), Some(2));
}

#[tokio::test]
async fn admin_can_start_purchase_and_complete() {
    let Some(app) = common::app().await else {
        return;
    };

    let bob = app.token_for("bob").await;
    let admin = app.token_for("admin").await;
    let id = create_ticket(&app, &bob, "Lego Star Wars").await;

    for (action, expected) in [
        ("approve", "APPROVED"),
        ("start-purchase", "IN_PROGRESS"),
        ("complete", "COMPLETED"),
    ] {
        let (status, body) = app
            .post_empty(&format!("/api/v1/tickets/{id}/{action}"), Some(&admin))
            .await;

        assert_eq!(status, 200, "{action} -> {body}");
        assert_eq!(body["status"], expected);
    }
}

// ===========================================================================
// T046 — cancellation is owner-only, not an admin privilege (FR-014)
// ===========================================================================

#[tokio::test]
async fn another_requester_cannot_cancel_your_ticket() {
    let Some(app) = common::app().await else {
        return;
    };

    let bob = app.token_for("bob").await;
    let alice = app.token_for("alice").await;
    let id = create_ticket(&app, &bob, "Lego Star Wars").await;

    let (status, body) = app
        .post_empty(&format!("/api/v1/tickets/{id}/cancel"), Some(&alice))
        .await;

    // 404, never 403 — existence is not disclosed.
    assert_eq!(status, 404, "{body}");
    assert_eq!(body["error"]["code"], "NOT_FOUND");

    let (_, view) = app.get(&format!("/api/v1/tickets/{id}"), Some(&bob)).await;
    assert_eq!(view["status"], "PENDING", "must not change");
    assert_eq!(view["history"].as_array().map(Vec::len), Some(1));
}

#[tokio::test]
async fn an_admin_cannot_cancel_someone_elses_ticket() {
    let Some(app) = common::app().await else {
        return;
    };

    let bob = app.token_for("bob").await;
    let admin = app.token_for("admin").await;
    let id = create_ticket(&app, &bob, "Lego Star Wars").await;

    let (status, body) = app
        .post_empty(&format!("/api/v1/tickets/{id}/cancel"), Some(&admin))
        .await;

    assert_eq!(status, 404, "{body}");
    assert_eq!(body["error"]["code"], "NOT_FOUND");

    let (_, view) = app.get(&format!("/api/v1/tickets/{id}"), Some(&bob)).await;
    assert_eq!(view["status"], "PENDING");
}

#[tokio::test]
async fn an_admin_may_cancel_a_ticket_they_own() {
    let Some(app) = common::app().await else {
        return;
    };

    let admin = app.token_for("admin").await;
    let id = create_ticket(&app, &admin, "Dad's own request").await;

    let (status, body) = app
        .post_empty(&format!("/api/v1/tickets/{id}/cancel"), Some(&admin))
        .await;

    assert_eq!(status, 200, "{body}");
    assert_eq!(body["status"], "CANCELLED");
}

#[tokio::test]
async fn cancelling_a_missing_ticket_gets_404() {
    let Some(app) = common::app().await else {
        return;
    };

    let bob = app.token_for("bob").await;
    let missing = uuid::Uuid::new_v4();

    let (status, body) = app
        .post_empty(&format!("/api/v1/tickets/{missing}/cancel"), Some(&bob))
        .await;

    assert_eq!(status, 404, "{body}");
    assert_eq!(body["error"]["code"], "NOT_FOUND");
}
