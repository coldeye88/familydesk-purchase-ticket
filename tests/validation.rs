//! T026 — ticket creation validation (FR-004).
//!
//! Every refusal must be `400 VALIDATION_ERROR` **and** must leave no ticket behind.

mod common;

use serde_json::{Value, json};

/// Submit a creation body as `bob` and return `(status, body)`.
async fn create(app: &common::TestApp, body: Value) -> (u16, Value) {
    let token = app.token_for("bob").await;
    app.post_json("/api/v1/tickets", Some(&token), body).await
}

/// Count tickets currently visible to `bob`.
async fn ticket_count(app: &common::TestApp) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM tickets")
        .fetch_one(&app.pool)
        .await
        .expect("count")
}

fn valid() -> Value {
    json!({
        "item_name": "Lego Star Wars",
        "price_idr": 450_000,
        "priority": "MEDIUM",
        "reason": "Birthday gift",
    })
}

#[tokio::test]
async fn a_fully_valid_body_creates_a_pending_ticket() {
    let Some(app) = common::app().await else {
        return;
    };

    let (status, body) = create(&app, valid()).await;

    assert_eq!(status, 201, "{body}");
    assert_eq!(body["status"], "PENDING");
    assert_eq!(body["priority"], "MEDIUM");
    assert!(body["rejection_reason"].is_null(), "{body}");
    assert_eq!(body["history"].as_array().map(Vec::len), Some(1));
}

#[tokio::test]
async fn price_must_be_positive() {
    let Some(app) = common::app().await else {
        return;
    };

    for price in [0, -1, i64::MIN + 1] {
        let mut body = valid();
        body["price_idr"] = json!(price);

        let (status, response) = create(&app, body).await;

        assert_eq!(status, 400, "price {price} -> {response}");
        assert_eq!(response["error"]["code"], "VALIDATION_ERROR", "{response}");
        assert_eq!(ticket_count(&app).await, 0, "price {price} left a ticket");
    }
}

#[tokio::test]
async fn item_name_must_not_be_blank() {
    let Some(app) = common::app().await else {
        return;
    };

    for name in ["", "   ", "\t\n"] {
        let mut body = valid();
        body["item_name"] = json!(name);

        let (status, response) = create(&app, body).await;

        assert_eq!(status, 400, "name {name:?} -> {response}");
        assert_eq!(response["error"]["code"], "VALIDATION_ERROR", "{response}");
    }

    assert_eq!(ticket_count(&app).await, 0);
}

#[tokio::test]
async fn item_name_is_bounded_to_two_hundred_characters() {
    let Some(app) = common::app().await else {
        return;
    };

    let mut at_limit = valid();
    at_limit["item_name"] = json!("a".repeat(200));
    let (status, body) = create(&app, at_limit).await;
    assert_eq!(status, 201, "200 chars must be accepted: {body}");

    let mut over_limit = valid();
    over_limit["item_name"] = json!("a".repeat(201));
    let (status, body) = create(&app, over_limit).await;
    assert_eq!(status, 400, "201 chars must be refused: {body}");
    assert_eq!(body["error"]["code"], "VALIDATION_ERROR");

    assert_eq!(
        ticket_count(&app).await,
        1,
        "only the accepted one may exist"
    );
}

#[tokio::test]
async fn reason_must_not_be_blank() {
    let Some(app) = common::app().await else {
        return;
    };

    for reason in ["", "   ", "\n"] {
        let mut body = valid();
        body["reason"] = json!(reason);

        let (status, response) = create(&app, body).await;

        assert_eq!(status, 400, "reason {reason:?} -> {response}");
        assert_eq!(response["error"]["code"], "VALIDATION_ERROR", "{response}");
    }

    assert_eq!(ticket_count(&app).await, 0);
}

#[tokio::test]
async fn unknown_priority_is_rejected() {
    let Some(app) = common::app().await else {
        return;
    };

    for priority in ["URGENT", "medium", ""] {
        let mut body = valid();
        body["priority"] = json!(priority);

        let (status, response) = create(&app, body).await;

        assert_eq!(status, 400, "priority {priority:?} -> {response}");
        assert_eq!(response["error"]["code"], "VALIDATION_ERROR", "{response}");
    }

    assert_eq!(ticket_count(&app).await, 0);
}

#[tokio::test]
async fn every_priority_in_the_enum_is_accepted() {
    let Some(app) = common::app().await else {
        return;
    };

    for priority in ["LOW", "MEDIUM", "HIGH"] {
        let mut body = valid();
        body["priority"] = json!(priority);

        let (status, response) = create(&app, body).await;

        assert_eq!(status, 201, "{priority} -> {response}");
        assert_eq!(response["priority"], priority);
    }
}

#[tokio::test]
async fn missing_fields_are_a_validation_error() {
    let Some(app) = common::app().await else {
        return;
    };

    for body in [
        json!({}),
        json!({ "item_name": "Lego" }),
        json!({ "item_name": "Lego", "price_idr": 1 }),
        json!({ "item_name": "Lego", "price_idr": 1, "priority": "LOW" }),
    ] {
        let (status, response) = create(&app, body.clone()).await;
        assert_eq!(status, 400, "{body} -> {response}");
        assert_eq!(response["error"]["code"], "VALIDATION_ERROR", "{response}");
    }

    assert_eq!(ticket_count(&app).await, 0);
}

#[tokio::test]
async fn a_malformed_uuid_path_is_a_validation_error() {
    let Some(app) = common::app().await else {
        return;
    };

    let bob = app.token_for("bob").await;
    let (status, body) = app.get("/api/v1/tickets/not-a-uuid", Some(&bob)).await;

    assert_eq!(status, 400, "{body}");
    assert_eq!(body["error"]["code"], "VALIDATION_ERROR", "{body}");
}

#[tokio::test]
async fn an_unknown_uuid_is_not_found() {
    let Some(app) = common::app().await else {
        return;
    };

    let bob = app.token_for("bob").await;
    let missing = uuid::Uuid::new_v4();
    let (status, body) = app
        .get(&format!("/api/v1/tickets/{missing}"), Some(&bob))
        .await;

    assert_eq!(status, 404, "{body}");
    assert_eq!(body["error"]["code"], "NOT_FOUND", "{body}");
}

#[tokio::test]
async fn an_unknown_status_filter_is_a_validation_error() {
    let Some(app) = common::app().await else {
        return;
    };

    let bob = app.token_for("bob").await;
    let (status, body) = app.get("/api/v1/tickets?status=NOPE", Some(&bob)).await;

    assert_eq!(status, 400, "{body}");
    assert_eq!(body["error"]["code"], "VALIDATION_ERROR", "{body}");
}

#[tokio::test]
async fn per_page_is_clamped_to_one_hundred() {
    let Some(app) = common::app().await else {
        return;
    };

    let bob = app.token_for("bob").await;
    let (status, body) = app
        .get("/api/v1/tickets?per_page=10000&page=1", Some(&bob))
        .await;

    assert_eq!(status, 200, "{body}");
    assert_eq!(body["meta"]["per_page"], 100, "{body}");
}

// ===========================================================================
// T033 — rejecting a ticket requires a real reason (FR-015)
// ===========================================================================

/// Create a ticket as `bob` and return its id.
async fn create_pending(app: &common::TestApp) -> String {
    let token = app.token_for("bob").await;
    let (status, body) = app
        .post_json(
            "/api/v1/tickets",
            Some(&token),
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

/// Current status of a ticket, read as `bob`.
async fn ticket_status(app: &common::TestApp, id: &str) -> String {
    let token = app.token_for("bob").await;
    let (code, body) = app
        .get(&format!("/api/v1/tickets/{id}"), Some(&token))
        .await;
    assert_eq!(code, 200, "{body}");
    body["status"].as_str().unwrap_or("MISSING").to_owned()
}

#[tokio::test]
async fn reject_without_a_reason_is_refused() {
    let Some(app) = common::app().await else {
        return;
    };

    let admin = app.token_for("admin").await;
    let id = create_pending(&app).await;

    for body in [
        json!({}),
        json!({ "reason": "" }),
        json!({ "reason": "   " }),
        json!({ "reason": "\n\t " }),
    ] {
        let (status, response) = app
            .post_json(
                &format!("/api/v1/tickets/{id}/reject"),
                Some(&admin),
                body.clone(),
            )
            .await;

        assert_eq!(status, 400, "{body} -> {response}");
        assert_eq!(response["error"]["code"], "VALIDATION_ERROR", "{response}");
        assert_eq!(
            ticket_status(&app, &id).await,
            "PENDING",
            "{body} changed the ticket"
        );
    }
}

#[tokio::test]
async fn reject_with_an_overlong_reason_is_refused() {
    let Some(app) = common::app().await else {
        return;
    };

    let admin = app.token_for("admin").await;
    let id = create_pending(&app).await;

    let (status, response) = app
        .post_json(
            &format!("/api/v1/tickets/{id}/reject"),
            Some(&admin),
            json!({ "reason": "r".repeat(1001) }),
        )
        .await;

    assert_eq!(status, 400, "{response}");
    assert_eq!(response["error"]["code"], "VALIDATION_ERROR", "{response}");
    assert_eq!(ticket_status(&app, &id).await, "PENDING");
}

#[tokio::test]
async fn reject_with_a_reason_succeeds_and_is_readable_by_the_owner() {
    let Some(app) = common::app().await else {
        return;
    };

    let admin = app.token_for("admin").await;
    let bob = app.token_for("bob").await;
    let id = create_pending(&app).await;

    let (status, body) = app
        .post_json(
            &format!("/api/v1/tickets/{id}/reject"),
            Some(&admin),
            json!({ "reason": "  Already bought a gift this month.  " }),
        )
        .await;

    assert_eq!(status, 200, "{body}");
    assert_eq!(body["status"], "REJECTED");
    // Stored trimmed.
    assert_eq!(
        body["rejection_reason"],
        "Already bought a gift this month."
    );

    let (code, owner_view) = app.get(&format!("/api/v1/tickets/{id}"), Some(&bob)).await;
    assert_eq!(code, 200, "{owner_view}");
    assert_eq!(
        owner_view["rejection_reason"],
        "Already bought a gift this month."
    );
}

#[tokio::test]
async fn a_refused_rejection_leaves_no_reason_behind() {
    let Some(app) = common::app().await else {
        return;
    };

    let admin = app.token_for("admin").await;
    let id = create_pending(&app).await;

    let (code, _) = app
        .post_json(
            &format!("/api/v1/tickets/{id}/reject"),
            Some(&admin),
            json!({ "reason": "" }),
        )
        .await;
    assert_eq!(code, 400);

    let bob = app.token_for("bob").await;
    let (_, body) = app.get(&format!("/api/v1/tickets/{id}"), Some(&bob)).await;
    assert!(body["rejection_reason"].is_null(), "{body}");
    assert_eq!(body["history"].as_array().map(Vec::len), Some(1), "{body}");
}
