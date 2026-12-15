//! **The single authoritative transition table** (FR-010, FR-011).
//!
//! Phase 2 (T015) implements:
//!
//! ```text
//! Pending    + Approve       -> Approved
//! Pending    + Reject        -> Rejected
//! Pending    + Cancel        -> Cancelled
//! Approved   + StartPurchase -> InProgress
//! InProgress + Complete      -> Completed
//! ```
//!
//! Every other `(status, action)` pair returns `TransitionError`. No other module may
//! contain this mapping.
