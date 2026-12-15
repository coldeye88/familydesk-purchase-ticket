//! The single error type and its HTTP representation (FR-017).
//!
//! Phase 2 (T013) implements `ApiError` and its `IntoResponse` impl producing
//! `{"error":{"code":..,"message":..,"details":[..]?}}` with the closed code set
//! `VALIDATION_ERROR` 400, `UNAUTHENTICATED` 401, `INVALID_CREDENTIALS` 401,
//! `FORBIDDEN` 403, `NOT_FOUND` 404, `INVALID_TRANSITION` 409, `INTERNAL_ERROR` 500.
