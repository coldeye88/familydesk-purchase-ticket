//! Request and response types with explicit validators (T019).
//!
//! Limits come from `data-model.md` and are quoted here so they are not left to
//! implementation-time discretion.

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::role::UserRole;
use crate::domain::status::{TicketPriority, TicketStatus};
use crate::error::{ApiError, FieldError};

/// `username` — 3 to 50 characters.
pub const USERNAME_MIN: usize = 3;
/// `username` — 3 to 50 characters.
pub const USERNAME_MAX: usize = 50;
/// `password` — at least 8 characters.
pub const PASSWORD_MIN: usize = 8;
/// `item_name` — 1 to 200 characters after trimming.
pub const ITEM_NAME_MAX: usize = 200;
/// `reason` — 1 to 1000 characters after trimming.
pub const REASON_MAX: usize = 1000;
/// `per_page` — 1 to 100.
pub const PER_PAGE_MAX: i64 = 100;
/// `per_page` default.
pub const PER_PAGE_DEFAULT: i64 = 20;
/// `page` default.
pub const PAGE_DEFAULT: i64 = 1;

// ---------------------------------------------------------------------------
// Auth
// ---------------------------------------------------------------------------

/// `POST /api/v1/auth/login` body.
#[derive(Debug, Clone, Deserialize)]
pub struct LoginRequest {
    /// The sign-in handle.
    pub username: String,
    /// The plaintext password. Never logged.
    pub password: String,
}

impl LoginRequest {
    /// Reject empty or out-of-range credentials before touching the database.
    pub fn validate(&self) -> Result<(), ApiError> {
        let mut fields = Vec::new();

        let username = self.username.trim();
        if username.is_empty() {
            fields.push(FieldError::new("username", "is required"));
        } else if !(USERNAME_MIN..=USERNAME_MAX).contains(&username.chars().count()) {
            fields.push(FieldError::new(
                "username",
                format!("must be {USERNAME_MIN}-{USERNAME_MAX} characters"),
            ));
        }

        if self.password.is_empty() {
            fields.push(FieldError::new("password", "is required"));
        }

        if fields.is_empty() {
            Ok(())
        } else {
            Err(ApiError::Validation(fields))
        }
    }
}

/// A user as returned by the API. Never carries `password_hash`.
#[derive(Debug, Clone, Serialize)]
pub struct UserDto {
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

/// `POST /api/v1/auth/login` response.
#[derive(Debug, Clone, Serialize)]
pub struct LoginResponse {
    /// The bearer token.
    pub token: String,
    /// When the token stops working (UTC).
    pub expires_at: DateTime<Utc>,
    /// The authenticated user.
    pub user: UserDto,
}

// ---------------------------------------------------------------------------
// Tickets — requests
// ---------------------------------------------------------------------------

/// `POST /api/v1/tickets` body.
#[derive(Debug, Clone, Deserialize)]
pub struct CreateTicketRequest {
    /// What to buy.
    pub item_name: String,
    /// Price in whole rupiah.
    pub price_idr: i64,
    /// Urgency label.
    pub priority: TicketPriority,
    /// The requester's justification.
    pub reason: String,
}

impl CreateTicketRequest {
    /// Enforce `item_name` 1–200, `price_idr` > 0, `reason` 1–1000 (all trimmed).
    pub fn validate(&self) -> Result<(), ApiError> {
        let mut fields = Vec::new();

        let item_name = self.item_name.trim();
        if item_name.is_empty() {
            fields.push(FieldError::new("item_name", "is required"));
        } else if item_name.chars().count() > ITEM_NAME_MAX {
            fields.push(FieldError::new(
                "item_name",
                format!("must be at most {ITEM_NAME_MAX} characters"),
            ));
        }

        if self.price_idr <= 0 {
            fields.push(FieldError::new("price_idr", "must be greater than 0"));
        }

        let reason = self.reason.trim();
        if reason.is_empty() {
            fields.push(FieldError::new("reason", "is required"));
        } else if reason.chars().count() > REASON_MAX {
            fields.push(FieldError::new(
                "reason",
                format!("must be at most {REASON_MAX} characters"),
            ));
        }

        if fields.is_empty() {
            Ok(())
        } else {
            Err(ApiError::Validation(fields))
        }
    }

    /// The trimmed item name, safe to persist.
    pub fn item_name_trimmed(&self) -> &str {
        self.item_name.trim()
    }

    /// The trimmed reason, safe to persist.
    pub fn reason_trimmed(&self) -> &str {
        self.reason.trim()
    }
}

/// `POST /api/v1/tickets/{id}/reject` body.
#[derive(Debug, Clone, Deserialize)]
pub struct RejectTicketRequest {
    /// Why the request was refused. Required and must not be blank (FR-015).
    pub reason: String,
}

impl RejectTicketRequest {
    /// Enforce a non-empty, non-whitespace reason of at most 1000 characters.
    pub fn validate(&self) -> Result<(), ApiError> {
        let reason = self.reason.trim();

        if reason.is_empty() {
            return Err(ApiError::Validation(vec![FieldError::new(
                "reason",
                "is required when rejecting a ticket",
            )]));
        }

        if reason.chars().count() > REASON_MAX {
            return Err(ApiError::Validation(vec![FieldError::new(
                "reason",
                format!("must be at most {REASON_MAX} characters"),
            )]));
        }

        Ok(())
    }

    /// The trimmed reason, safe to persist.
    pub fn reason_trimmed(&self) -> &str {
        self.reason.trim()
    }
}

// ---------------------------------------------------------------------------
// Extractor rejection helpers
//
// Axum's built-in rejections serialise their own shape. These adapters keep every response
// inside the FR-017 envelope.
// ---------------------------------------------------------------------------

/// Map a body rejection to `400 VALIDATION_ERROR`.
pub fn validation_from_json_rejection(rejection: JsonRejection) -> ApiError {
    ApiError::Validation(vec![FieldError::new("body", rejection.body_text())])
}

/// Map a malformed path parameter to `400 VALIDATION_ERROR`.
pub fn validation_from_path_rejection(rejection: PathRejection) -> ApiError {
    ApiError::Validation(vec![FieldError::new("id", rejection.body_text())])
}

/// Map a malformed query string to `400 VALIDATION_ERROR`.
pub fn validation_from_query_rejection(rejection: QueryRejection) -> ApiError {
    ApiError::Validation(vec![FieldError::new("query", rejection.body_text())])
}

// ---------------------------------------------------------------------------
// Tickets — responses
// ---------------------------------------------------------------------------

/// A requester, as embedded in ticket responses.
#[derive(Debug, Clone, Serialize)]
pub struct RequesterRef {
    /// Stable identifier.
    pub id: Uuid,
    /// Human label.
    pub display_name: String,
}

/// A ticket in a list.
#[derive(Debug, Clone, Serialize)]
pub struct TicketSummary {
    /// Stable identifier.
    pub id: Uuid,
    /// What to buy.
    pub item_name: String,
    /// Price in whole rupiah.
    pub price_idr: i64,
    /// Urgency label.
    pub priority: TicketPriority,
    /// Current lifecycle status.
    pub status: TicketStatus,
    /// The owning requester.
    pub requester: RequesterRef,
    /// Creation time (UTC).
    pub created_at: DateTime<Utc>,
    /// Last modification time (UTC).
    pub updated_at: DateTime<Utc>,
}

/// One applied status change.
#[derive(Debug, Clone, Serialize)]
pub struct HistoryEntryDto {
    /// Stable identifier.
    pub id: Uuid,
    /// Previous status; `null` marks the creation entry.
    pub from_status: Option<TicketStatus>,
    /// Resulting status.
    pub to_status: TicketStatus,
    /// Who performed the change.
    pub actor: RequesterRef,
    /// Free-text note, such as a rejection reason.
    pub note: Option<String>,
    /// When it happened (UTC).
    pub created_at: DateTime<Utc>,
}

/// A ticket with its full ordered history.
#[derive(Debug, Clone, Serialize)]
pub struct TicketDetail {
    /// Stable identifier.
    pub id: Uuid,
    /// What to buy.
    pub item_name: String,
    /// Price in whole rupiah.
    pub price_idr: i64,
    /// Urgency label.
    pub priority: TicketPriority,
    /// The requester's justification.
    pub reason: String,
    /// The Admin's reason when rejected; `null` otherwise.
    pub rejection_reason: Option<String>,
    /// Current lifecycle status.
    pub status: TicketStatus,
    /// The owning requester.
    pub requester: RequesterRef,
    /// Creation time (UTC).
    pub created_at: DateTime<Utc>,
    /// Last modification time (UTC).
    pub updated_at: DateTime<Utc>,
    /// Status changes, oldest first.
    pub history: Vec<HistoryEntryDto>,
}

// ---------------------------------------------------------------------------
// Pagination
// ---------------------------------------------------------------------------

/// Pagination metadata.
#[derive(Debug, Clone, Serialize)]
pub struct PageMeta {
    /// This page number, 1-based.
    pub page: i64,
    /// Items per page.
    pub per_page: i64,
    /// Total matching items.
    pub total: i64,
    /// Total pages; `0` when there are no items.
    pub total_pages: i64,
}

/// A paginated list.
#[derive(Debug, Clone, Serialize)]
pub struct Page<T> {
    /// The items on this page.
    pub data: Vec<T>,
    /// Pagination metadata.
    pub meta: PageMeta,
}

impl<T> Page<T> {
    /// Build a page from the items and the unfiltered total.
    pub fn new(data: Vec<T>, total: i64, page: i64, per_page: i64) -> Self {
        let per_page = per_page.max(1);
        let total_pages = if total <= 0 {
            0
        } else {
            (total + per_page - 1) / per_page
        };

        Self {
            data,
            meta: PageMeta {
                page,
                per_page,
                total,
                total_pages,
            },
        }
    }
}

/// `?status=&page=&per_page=` on list endpoints.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct TicketListQuery {
    /// Optional status filter.
    pub status: Option<String>,
    /// 1-based page number.
    pub page: Option<i64>,
    /// Items per page, clamped to 1..=100.
    pub per_page: Option<i64>,
}

impl TicketListQuery {
    /// The parsed status filter, if any.
    pub fn status_filter(&self) -> Result<Option<TicketStatus>, ApiError> {
        match self.status.as_deref().map(str::trim) {
            None | Some("") => Ok(None),
            Some(raw) => raw.parse::<TicketStatus>().map(Some).map_err(|_| {
                ApiError::Validation(vec![FieldError::new(
                    "status",
                    format!(
                        "must be one of {}",
                        TicketStatus::ALL
                            .iter()
                            .map(|status| status.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                )])
            }),
        }
    }

    /// The page number, defaulting to 1 and never below 1.
    pub fn page(&self) -> i64 {
        self.page.unwrap_or(PAGE_DEFAULT).max(1)
    }

    /// Items per page, default 20, clamped to 1..=100.
    pub fn per_page(&self) -> i64 {
        self.per_page
            .unwrap_or(PER_PAGE_DEFAULT)
            .clamp(1, PER_PAGE_MAX)
    }

    /// The SQL offset for this page.
    pub fn offset(&self) -> i64 {
        (self.page() - 1) * self.per_page()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_request(item_name: &str, price_idr: i64, reason: &str) -> CreateTicketRequest {
        CreateTicketRequest {
            item_name: item_name.to_owned(),
            price_idr,
            priority: TicketPriority::Medium,
            reason: reason.to_owned(),
        }
    }

    #[test]
    fn valid_create_request_is_accepted() {
        assert!(
            create_request("Lego Star Wars", 450_000, "Birthday gift")
                .validate()
                .is_ok()
        );
    }

    #[test]
    fn price_must_be_positive() {
        for price in [0, -1, i64::MIN] {
            let err = create_request("Lego", price, "gift")
                .validate()
                .unwrap_err();
            assert_eq!(err.code(), crate::error::ErrorCode::ValidationError);
        }
    }

    #[test]
    fn item_name_must_not_be_blank() {
        assert!(create_request("", 1, "gift").validate().is_err());
        assert!(create_request("   ", 1, "gift").validate().is_err());
    }

    #[test]
    fn item_name_length_is_bounded() {
        assert!(
            create_request(&"a".repeat(ITEM_NAME_MAX), 1, "g")
                .validate()
                .is_ok()
        );
        assert!(
            create_request(&"a".repeat(ITEM_NAME_MAX + 1), 1, "g")
                .validate()
                .is_err()
        );
    }

    #[test]
    fn reason_must_not_be_blank() {
        assert!(create_request("Lego", 1, "").validate().is_err());
        assert!(create_request("Lego", 1, "  \t ").validate().is_err());
    }

    #[test]
    fn reason_length_is_bounded() {
        assert!(
            create_request("Lego", 1, &"r".repeat(REASON_MAX))
                .validate()
                .is_ok()
        );
        assert!(
            create_request("Lego", 1, &"r".repeat(REASON_MAX + 1))
                .validate()
                .is_err()
        );
    }

    #[test]
    fn reject_requires_non_blank_reason() {
        for reason in ["", "   ", "\n\t"] {
            let err = RejectTicketRequest {
                reason: reason.to_owned(),
            }
            .validate()
            .unwrap_err();
            assert_eq!(err.code(), crate::error::ErrorCode::ValidationError);
        }
    }

    #[test]
    fn reject_accepts_a_real_reason() {
        assert!(
            RejectTicketRequest {
                reason: "Not this month.".to_owned()
            }
            .validate()
            .is_ok()
        );
    }

    #[test]
    fn page_defaults_and_clamps() {
        let query = TicketListQuery::default();
        assert_eq!(query.page(), PAGE_DEFAULT);
        assert_eq!(query.per_page(), PER_PAGE_DEFAULT);

        let clamped = TicketListQuery {
            status: None,
            page: Some(0),
            per_page: Some(10_000),
        };
        assert_eq!(clamped.page(), 1);
        assert_eq!(clamped.per_page(), PER_PAGE_MAX);
    }

    #[test]
    fn unknown_status_filter_is_refused() {
        let query = TicketListQuery {
            status: Some("NOPE".to_owned()),
            page: None,
            per_page: None,
        };
        assert!(query.status_filter().is_err());
    }

    #[test]
    fn empty_status_filter_means_no_filter() {
        for raw in [None, Some(String::new()), Some("  ".to_owned())] {
            let query = TicketListQuery {
                status: raw,
                page: None,
                per_page: None,
            };
            assert_eq!(query.status_filter().expect("ok"), None);
        }
    }

    #[test]
    fn total_pages_is_zero_for_empty_results() {
        let page: Page<u8> = Page::new(Vec::new(), 0, 1, 20);
        assert_eq!(page.meta.total_pages, 0);
    }
}
