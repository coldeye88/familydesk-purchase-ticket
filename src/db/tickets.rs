//! Ticket queries (T021).
//!
//! `apply_transition` (T035) adds the compare-and-swap writer; `load_history` (T050)
//! refines the ordering. Both live here so every write to `tickets` and `ticket_history`
//! goes through one module.

use chrono::{DateTime, Utc};
use sqlx::{PgPool, Postgres, QueryBuilder};
use uuid::Uuid;

use crate::api::dto::CreateTicketRequest;
use crate::domain::status::{Action, TicketPriority, TicketStatus};
use crate::domain::transition::next_status;
use crate::error::{ApiError, FieldError};

/// Which tickets a caller may see.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TicketScope {
    /// An Admin sees everything.
    All,
    /// A requester sees only their own (FR-006).
    OwnedBy(Uuid),
}

/// A ticket joined with its requester's display name.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct TicketRow {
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
    /// The Admin's reason when rejected.
    pub rejection_reason: Option<String>,
    /// The owning requester.
    pub requester_id: Uuid,
    /// The owning requester's display name.
    pub requester_display_name: String,
    /// Current lifecycle status.
    pub status: TicketStatus,
    /// Creation time (UTC).
    pub created_at: DateTime<Utc>,
    /// Last modification time (UTC).
    pub updated_at: DateTime<Utc>,
}

/// A history entry joined with its actor's display name.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct HistoryRow {
    /// Stable identifier.
    pub id: Uuid,
    /// The ticket this entry belongs to.
    pub ticket_id: Uuid,
    /// Previous status; `None` marks the creation entry.
    pub from_status: Option<TicketStatus>,
    /// Resulting status.
    pub to_status: TicketStatus,
    /// Who performed the change.
    pub actor_id: Uuid,
    /// The actor's display name.
    pub actor_display_name: String,
    /// Free-text note, such as a rejection reason.
    pub note: Option<String>,
    /// When it happened (UTC).
    pub created_at: DateTime<Utc>,
}

const TICKET_COLUMNS: &str = "t.id,
     t.item_name,
     t.price_idr,
     t.priority,
     t.reason,
     t.rejection_reason,
     t.requester_id,
     u.display_name AS requester_display_name,
     t.status,
     t.created_at,
     t.updated_at";

const TICKET_FROM: &str = "FROM tickets t
     JOIN users u ON u.id = t.requester_id";

/// Create a ticket owned by `requester_id`, in `PENDING`, with its creation history entry.
///
/// FR-005 and FR-016: the ticket and the `NULL -> PENDING` history row are written in one
/// transaction, so a ticket can never exist without a matching history entry.
pub async fn create_ticket(
    pool: &PgPool,
    requester_id: Uuid,
    request: &CreateTicketRequest,
) -> Result<TicketRow, ApiError> {
    let mut tx = pool.begin().await?;

    let ticket_id: Uuid = sqlx::query_scalar(
        "INSERT INTO tickets (item_name, price_idr, priority, reason, requester_id, status)
         VALUES ($1, $2, $3, $4, $5, 'PENDING')
         RETURNING id",
    )
    .bind(request.item_name_trimmed())
    .bind(request.price_idr)
    .bind(request.priority)
    .bind(request.reason_trimmed())
    .bind(requester_id)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO ticket_history (ticket_id, from_status, to_status, actor_id)
         VALUES ($1, NULL, 'PENDING', $2)",
    )
    .bind(ticket_id)
    .bind(requester_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    get_ticket(pool, ticket_id).await?.ok_or_else(|| {
        ApiError::internal_msg(
            "create_ticket",
            std::io::Error::other("ticket vanished after insert"),
        )
    })
}

/// Load one ticket by id, or `None` when it does not exist.
pub async fn get_ticket(pool: &PgPool, id: Uuid) -> Result<Option<TicketRow>, ApiError> {
    let sql = format!("SELECT {TICKET_COLUMNS} {TICKET_FROM} WHERE t.id = $1");

    sqlx::query_as::<_, TicketRow>(&sql)
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(ApiError::from)
}

/// List tickets visible to `scope`, newest first, with optional status filter.
///
/// Returns the page's rows and the total matching count.
pub async fn list_tickets(
    pool: &PgPool,
    scope: TicketScope,
    status: Option<TicketStatus>,
    limit: i64,
    offset: i64,
) -> Result<(Vec<TicketRow>, i64), ApiError> {
    let mut rows: QueryBuilder<Postgres> =
        QueryBuilder::new(format!("SELECT {TICKET_COLUMNS} {TICKET_FROM} WHERE TRUE"));

    let mut counts: QueryBuilder<Postgres> =
        QueryBuilder::new(format!("SELECT count(*) {TICKET_FROM} WHERE TRUE"));

    if let TicketScope::OwnedBy(requester_id) = scope {
        rows.push(" AND t.requester_id = ").push_bind(requester_id);
        counts
            .push(" AND t.requester_id = ")
            .push_bind(requester_id);
    }

    if let Some(status) = status {
        rows.push(" AND t.status = ").push_bind(status);
        counts.push(" AND t.status = ").push_bind(status);
    }

    rows.push(" ORDER BY t.created_at DESC, t.id DESC LIMIT ")
        .push_bind(limit)
        .push(" OFFSET ")
        .push_bind(offset);

    let page = rows
        .build_query_as::<TicketRow>()
        .fetch_all(pool)
        .await
        .map_err(ApiError::from)?;

    let total: i64 = counts
        .build_query_scalar::<i64>()
        .fetch_one(pool)
        .await
        .map_err(ApiError::from)?;

    Ok((page, total))
}

/// Load a ticket's history, oldest first (FR-008, FR-016).
///
/// T050: the ordering is `created_at ASC, id ASC` and the actor's `display_name` is joined in
/// here, so [`crate::api::tickets`] can map straight to the documented
/// `TicketDetail.history` shape — `{ id, from_status, to_status, actor: { id, display_name },
/// note, created_at }` — without a second lookup.
///
/// `created_at` defaults to `now()`, which Postgres fixes at transaction start. Each
/// transition is its own transaction, so consecutive entries never share a timestamp; `id` is
/// only a tiebreaker.
pub async fn load_history(pool: &PgPool, ticket_id: Uuid) -> Result<Vec<HistoryRow>, ApiError> {
    sqlx::query_as::<_, HistoryRow>(
        "SELECT h.id,
                h.ticket_id,
                h.from_status,
                h.to_status,
                h.actor_id,
                u.display_name AS actor_display_name,
                h.note,
                h.created_at
           FROM ticket_history h
           JOIN users u ON u.id = h.actor_id
          WHERE h.ticket_id = $1
          ORDER BY h.created_at ASC, h.id ASC",
    )
    .bind(ticket_id)
    .fetch_all(pool)
    .await
    .map_err(ApiError::from)
}

/// Apply one lifecycle `action` to a ticket, or refuse without changing anything.
///
/// This is the **only** writer of `tickets.status` and the only writer of
/// `ticket_history` outside ticket creation (T035, FR-010, FR-011, FR-016).
///
/// The target status comes from [`crate::domain::transition::next_status`]. Persistence then
/// uses a compare-and-swap guard, `WHERE status = <the status we read>`, so a concurrent
/// change wins the race and the loser gets `409` with nothing written: no status change, no
/// history row. `note` becomes `rejection_reason` when rejecting and is `NULL` otherwise.
pub async fn apply_transition(
    pool: &PgPool,
    ticket_id: Uuid,
    action: Action,
    actor_id: Uuid,
    note: Option<&str>,
) -> Result<TicketRow, ApiError> {
    // FR-015: a rejection must carry a non-empty reason. Checked here as well as in the DTO
    // and the database, so no future write path can skip it.
    let note = note.map(str::trim).filter(|value| !value.is_empty());

    if action == Action::Reject && note.is_none() {
        return Err(ApiError::Validation(vec![FieldError::new(
            "reason",
            "is required when rejecting a ticket",
        )]));
    }

    let rejection_reason = if action == Action::Reject { note } else { None };

    let mut tx = pool.begin().await?;

    let current: Option<TicketStatus> =
        sqlx::query_scalar("SELECT status FROM tickets WHERE id = $1")
            .bind(ticket_id)
            .fetch_optional(&mut *tx)
            .await?;

    let Some(current) = current else {
        return Err(ApiError::NotFound(
            "no ticket with that identifier".to_owned(),
        ));
    };

    // The authoritative table decides; everything it refuses stops here.
    let target = next_status(current, action).map_err(|error| ApiError::InvalidTransition {
        current: error.current.to_string(),
        action: error.action.to_string(),
        message: error.message(),
    })?;

    // Compare-and-swap. Zero rows means another transaction already moved the ticket.
    let affected = sqlx::query(
        "UPDATE tickets
            SET status = $1, rejection_reason = $2
          WHERE id = $3 AND status = $4",
    )
    .bind(target)
    .bind(rejection_reason)
    .bind(ticket_id)
    .bind(current)
    .execute(&mut *tx)
    .await?
    .rows_affected();

    if affected == 0 {
        // Nothing was written: roll back so not even the read leaves a trace.
        tx.rollback().await.ok();

        return Err(ApiError::InvalidTransition {
            current: current.to_string(),
            action: action.to_string(),
            message: format!(
                "Ticket is {}; `{}` is not allowed (another change landed first).",
                current, action
            ),
        });
    }

    sqlx::query(
        "INSERT INTO ticket_history (ticket_id, from_status, to_status, actor_id, note)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(ticket_id)
    .bind(current)
    .bind(target)
    .bind(actor_id)
    .bind(note)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    get_ticket(pool, ticket_id).await?.ok_or_else(|| {
        ApiError::internal_msg(
            "apply_transition",
            std::io::Error::other("ticket vanished after transition"),
        )
    })
}
