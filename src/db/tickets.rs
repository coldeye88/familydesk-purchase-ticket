//! Ticket queries and the compare-and-swap transition writer.
//!
//! Phase 2 (T021) implements `create_ticket` (ticket + `null -> PENDING` history row in one
//! transaction), `get_ticket`, `list_tickets`, and `load_history`.
//! T035 adds `apply_transition` with the CAS guard `WHERE status = $expected`.
