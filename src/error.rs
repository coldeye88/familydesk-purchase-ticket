//! The single error type and its HTTP representation (T013, FR-017).
//!
//! Every non-2xx response body is:
//!
//! ```json
//! { "error": { "code": "INVALID_TRANSITION", "message": "…", "details": [] } }
//! ```
//!
//! `details` appears only for [`ApiError::Validation`]. The code set is closed, so clients can
//! branch on it without parsing prose.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};

/// Stable, machine-readable error codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    /// 400 — malformed or missing input.
    ValidationError,
    /// 401 — missing, malformed, or expired credentials.
    Unauthenticated,
    /// 401 — login username/password mismatch.
    InvalidCredentials,
    /// 403 — the caller's role is not permitted.
    Forbidden,
    /// 404 — no such resource, or not visible to this caller.
    NotFound,
    /// 409 — the action is not allowed from the ticket's current status.
    InvalidTransition,
    /// 500 — unexpected failure. No internal detail is returned.
    InternalError,
}

impl ErrorCode {
    /// The HTTP status paired with this code.
    pub const fn status(self) -> StatusCode {
        match self {
            Self::ValidationError => StatusCode::BAD_REQUEST,
            Self::Unauthenticated | Self::InvalidCredentials => StatusCode::UNAUTHORIZED,
            Self::Forbidden => StatusCode::FORBIDDEN,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::InvalidTransition => StatusCode::CONFLICT,
            Self::InternalError => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

/// One field-level validation problem, surfaced in `error.details`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldError {
    /// The offending request field.
    pub field: String,
    /// What is wrong with it, in plain language.
    pub issue: String,
}

impl FieldError {
    /// Build a field error.
    pub fn new(field: impl Into<String>, issue: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            issue: issue.into(),
        }
    }
}

/// The `error` object inside the response envelope.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorDetail {
    /// Stable machine-readable code.
    pub code: ErrorCode,
    /// Human-readable explanation.
    pub message: String,
    /// Field-level problems. Present only for [`ErrorCode::ValidationError`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<Vec<FieldError>>,
}

/// The response envelope.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorBody {
    /// The error itself.
    pub error: ErrorDetail,
}

/// Every failure this service can return.
#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    /// 400 — input failed validation.
    #[error("validation failed")]
    Validation(Vec<FieldError>),

    /// 400 — a single validation problem.
    #[error("{1}")]
    InvalidField(&'static str, String),

    /// 401 — credentials missing or unusable.
    #[error("{0}")]
    Unauthenticated(String),

    /// 401 — login rejected.
    #[error("invalid username or password")]
    InvalidCredentials,

    /// 403 — role not permitted.
    #[error("{0}")]
    Forbidden(String),

    /// 404 — not found or not visible.
    #[error("{0}")]
    NotFound(String),

    /// 409 — illegal state transition.
    #[error("{message}")]
    InvalidTransition {
        /// The status the ticket is actually in.
        current: String,
        /// The action that was refused.
        action: String,
        /// Human-readable explanation.
        message: String,
    },

    /// 500 — anything unexpected. Logged, never returned verbatim.
    #[error("internal server error")]
    Internal(#[source] Box<dyn std::error::Error + Send + Sync>),
}

impl ApiError {
    /// Wrap any error as an internal failure, logging it out of band.
    pub fn internal(err: impl std::error::Error + Send + Sync + 'static) -> Self {
        tracing::error!(error = %err, "internal error");
        Self::Internal(Box::new(err))
    }

    /// Wrap any error while keeping a short context label in the log.
    pub fn internal_msg(
        context: &'static str,
        err: impl std::error::Error + Send + Sync + 'static,
    ) -> Self {
        tracing::error!(context, error = %err, "internal error");
        Self::Internal(Box::new(err))
    }

    /// The stable code for this error.
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::Validation(_) | Self::InvalidField(..) => ErrorCode::ValidationError,
            Self::Unauthenticated(_) => ErrorCode::Unauthenticated,
            Self::InvalidCredentials => ErrorCode::InvalidCredentials,
            Self::Forbidden(_) => ErrorCode::Forbidden,
            Self::NotFound(_) => ErrorCode::NotFound,
            Self::InvalidTransition { .. } => ErrorCode::InvalidTransition,
            Self::Internal(_) => ErrorCode::InternalError,
        }
    }

    /// The public message. Internal failures never leak their cause.
    fn public_message(&self) -> String {
        match self {
            Self::Validation(fields) => {
                if fields.is_empty() {
                    "validation failed".to_owned()
                } else {
                    format!(
                        "validation failed: {}",
                        fields
                            .iter()
                            .map(|f| format!("{} {}", f.field, f.issue))
                            .collect::<Vec<_>>()
                            .join("; ")
                    )
                }
            }
            Self::InvalidField(_, issue) => issue.clone(),
            Self::Unauthenticated(message) | Self::Forbidden(message) | Self::NotFound(message) => {
                message.clone()
            }
            Self::InvalidCredentials => "invalid username or password".to_owned(),
            Self::InvalidTransition { message, .. } => message.clone(),
            Self::Internal(_) => "internal server error".to_owned(),
        }
    }

    /// Field-level details, present only for validation failures.
    fn details(&self) -> Option<Vec<FieldError>> {
        match self {
            Self::Validation(fields) => Some(fields.clone()),
            Self::InvalidField(field, issue) => Some(vec![FieldError::new(*field, issue.clone())]),
            _ => None,
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let code = self.code();
        let body = ErrorBody {
            error: ErrorDetail {
                code,
                message: self.public_message(),
                details: self.details(),
            },
        };

        (code.status(), Json(body)).into_response()
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(err: sqlx::Error) -> Self {
        Self::internal_msg("database error", err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_map_to_documented_statuses() {
        assert_eq!(ErrorCode::ValidationError.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            ErrorCode::Unauthenticated.status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            ErrorCode::InvalidCredentials.status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(ErrorCode::Forbidden.status(), StatusCode::FORBIDDEN);
        assert_eq!(ErrorCode::NotFound.status(), StatusCode::NOT_FOUND);
        assert_eq!(ErrorCode::InvalidTransition.status(), StatusCode::CONFLICT);
        assert_eq!(
            ErrorCode::InternalError.status(),
            StatusCode::INTERNAL_SERVER_ERROR
        );
    }

    #[test]
    fn internal_errors_do_not_leak_their_cause() {
        let err = ApiError::Internal(Box::new(std::io::Error::other("secret table name")));
        assert_eq!(err.public_message(), "internal server error");
    }

    #[test]
    fn validation_details_are_present_only_for_validation() {
        let validation = ApiError::Validation(vec![FieldError::new("price_idr", "must be > 0")]);
        assert!(validation.details().is_some());

        let not_found = ApiError::NotFound("Ticket not found".to_owned());
        assert!(not_found.details().is_none());
    }
}
