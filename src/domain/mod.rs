//! Domain types and rules.
//!
//! - [`role`] — `UserRole` (T014)
//! - [`status`] — `TicketStatus`, `TicketPriority`, `Action` (T014)
//! - [`ticket`] — `Ticket`, `TicketDetail`, `HistoryEntry` (T014)
//! - [`transition`] — **the single authoritative transition table** (T015, FR-010)

pub mod role;
pub mod status;
pub mod ticket;
pub mod transition;
