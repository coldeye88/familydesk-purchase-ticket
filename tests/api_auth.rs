//! T024 — login, token handling, and the unauthenticated surface.
//!
//! Nothing here may reveal whether an account exists, and no response may carry a password.

mod common;

use serde_json::json;

#[tokio::test]
async fn login_succeeds_with_valid_credentials() {
    let Some(app) = common::app().await else {
        return;
    };

    let (status, body) = app
        .post_json(
            "/api/v1/auth/login",
            None,
            json!({ "username": "bob", "password": "dev-password-bob" }),
        )
        .await;

    assert_eq!(status, 200, "{body}");
    assert_eq!(body["user"]["username"], "bob");
    assert_eq!(body["user"]["role"], "REQUESTER");
    assert_eq!(body["user"]["display_name"], "Bob");
    assert!(body["expires_at"].is_string(), "{body}");
    assert!(
        body["token"].as_str().is_some_and(|token| token.len() > 20),
        "token missing or too short: {body}"
    );
}

#[tokio::test]
async fn admin_login_reports_the_admin_role() {
    let Some(app) = common::app().await else {
        return;
    };

    let (status, body) = app
        .post_json(
            "/api/v1/auth/login",
            None,
            json!({ "username": "admin", "password": "dev-password-admin" }),
        )
        .await;

    assert_eq!(status, 200, "{body}");
    assert_eq!(body["user"]["role"], "ADMIN");
}

#[tokio::test]
async fn username_match_is_case_insensitive() {
    let Some(app) = common::app().await else {
        return;
    };

    let (status, body) = app
        .post_json(
            "/api/v1/auth/login",
            None,
            json!({ "username": "BOB", "password": "dev-password-bob" }),
        )
        .await;

    assert_eq!(status, 200, "{body}");
    assert_eq!(body["user"]["username"], "bob");
}

#[tokio::test]
async fn wrong_password_and_unknown_user_are_indistinguishable() {
    let Some(app) = common::app().await else {
        return;
    };

    let (wrong_status, wrong_body) = app
        .post_json(
            "/api/v1/auth/login",
            None,
            json!({ "username": "bob", "password": "definitely-not-it" }),
        )
        .await;

    let (unknown_status, unknown_body) = app
        .post_json(
            "/api/v1/auth/login",
            None,
            json!({ "username": "nobody", "password": "definitely-not-it" }),
        )
        .await;

    assert_eq!(wrong_status, 401, "{wrong_body}");
    assert_eq!(unknown_status, 401, "{unknown_body}");
    assert_eq!(wrong_body["error"]["code"], "INVALID_CREDENTIALS");
    assert_eq!(unknown_body["error"]["code"], "INVALID_CREDENTIALS");
    assert_eq!(
        wrong_body["error"]["message"], unknown_body["error"]["message"],
        "the two failures must read identically"
    );
}

#[tokio::test]
async fn empty_credentials_are_a_validation_error() {
    let Some(app) = common::app().await else {
        return;
    };

    for body in [
        json!({ "username": "", "password": "x" }),
        json!({ "username": "bob", "password": "" }),
        json!({}),
    ] {
        let (status, response) = app
            .post_json("/api/v1/auth/login", None, body.clone())
            .await;
        assert_eq!(status, 400, "{body} -> {response}");
        assert_eq!(response["error"]["code"], "VALIDATION_ERROR", "{response}");
    }
}

#[tokio::test]
async fn login_response_never_contains_a_password() {
    let Some(app) = common::app().await else {
        return;
    };

    let (_, body) = app
        .post_json(
            "/api/v1/auth/login",
            None,
            json!({ "username": "bob", "password": "dev-password-bob" }),
        )
        .await;

    let rendered = body.to_string();
    assert!(!rendered.contains("password"), "{rendered}");
    assert!(!rendered.contains("dev-password-bob"), "{rendered}");
    assert!(!rendered.contains("$argon2"), "{rendered}");
}

#[tokio::test]
async fn protected_endpoints_require_a_token() {
    let Some(app) = common::app().await else {
        return;
    };

    let ticket_id = uuid::Uuid::nil();

    for path in [
        "/api/v1/tickets".to_owned(),
        format!("/api/v1/tickets/{ticket_id}"),
    ] {
        let (status, body) = app.get(&path, None).await;
        assert_eq!(status, 401, "{path} -> {body}");
        assert_eq!(body["error"]["code"], "UNAUTHENTICATED", "{body}");
    }
}

#[tokio::test]
async fn malformed_token_is_rejected() {
    let Some(app) = common::app().await else {
        return;
    };

    for token in ["not-a-jwt", "", "a.b.c"] {
        let (status, body) = app.get("/api/v1/tickets", Some(token)).await;
        assert_eq!(status, 401, "token `{token}` -> {body}");
        assert_eq!(body["error"]["code"], "UNAUTHENTICATED", "{body}");
    }
}

#[tokio::test]
async fn a_valid_token_is_accepted() {
    let Some(app) = common::app().await else {
        return;
    };

    let token = app.login("bob", "dev-password-bob").await;
    let (status, body) = app.get("/api/v1/tickets", Some(&token)).await;

    assert_eq!(status, 200, "{body}");
    assert!(body["data"].is_array(), "{body}");
    assert!(body["meta"].is_object(), "{body}");
}
