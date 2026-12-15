//! Environment-derived configuration. Phase 2 (T011) reads `DATABASE_URL` and `JWT_SECRET`
//! and fails fast when either is missing or too weak (FR-019).
