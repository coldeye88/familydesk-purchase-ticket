//! Ticket handlers: create, list, detail (Phase 3), plus the decision and lifecycle flows
//! added in Phases 4–6.

use axum::Json;
use axum::Router;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use sqlx::PgPool;
use uuid::Uuid;

use crate::api::dto::{
    CreateTicketRequest, HistoryEntryDto, Page, RejectTicketRequest, RequesterRef, TicketDetail,
    TicketListQuery, TicketSummary, validation_from_json_rejection, validation_from_path_rejection,
    validation_from_query_rejection,
};
use crate::auth::extractor::{AdminUser, AuthUser};
use crate::db::tickets::{self as tickets_db, HistoryRow, TicketRow, TicketScope};
use crate::domain::status::{Action, TicketStatus};
use crate::error::ApiError;
use crate::state::AppState;

/// Ticket routes, mounted under `/api/v1`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/tickets", get(list_tickets).post(create_ticket))
        // Static `pending` is matched before the `{id}` parameter route.
        .route("/tickets/pending", get(list_pending))
        .route("/tickets/{id}", get(get_ticket))
        .route("/tickets/{id}/approve", post(approve_ticket))
        .route("/tickets/{id}/reject", post(reject_ticket))
        .route("/tickets/{id}/start-purchase", post(start_purchase))
        .route("/tickets/{id}/complete", post(complete_ticket))
        .route("/tickets/{id}/cancel", post(cancel_ticket))
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

/// `POST /api/v1/tickets` — create a ticket owned by the caller (T028, FR-004, FR-005).
async fn create_ticket(
    State(state): State<AppState>,
    user: AuthUser,
    payload: Result<Json<CreateTicketRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<TicketDetail>), ApiError> {
    let Json(request) = payload.map_err(validation_from_json_rejection)?;
    request.validate()?;

    let row = tickets_db::create_ticket(&state.pool, user.id, &request).await?;
    let detail = detail_from(&state.pool, row).await?;

    Ok((StatusCode::CREATED, Json(detail)))
}

/// `GET /api/v1/tickets` — role-scoped list (T029, FR-006, FR-007).
///
/// A requester sees only their own tickets; an Admin sees everything.
async fn list_tickets(
    State(state): State<AppState>,
    user: AuthUser,
    query: Result<Query<TicketListQuery>, QueryRejection>,
) -> Result<Json<Page<TicketSummary>>, ApiError> {
    let Query(query) = query.map_err(validation_from_query_rejection)?;

    let status = query.status_filter()?;
    let scope = if user.is_admin() {
        TicketScope::All
    } else {
        TicketScope::OwnedBy(user.id)
    };

    let (rows, total) =
        tickets_db::list_tickets(&state.pool, scope, status, query.per_page(), query.offset())
            .await?;

    Ok(Json(Page::new(
        rows.into_iter().map(summary_from).collect(),
        total,
        query.page(),
        query.per_page(),
    )))
}

/// `GET /api/v1/tickets/{id}` — owner or Admin (T030, FR-008, FR-009).
///
/// A requester who does not own the ticket gets `404`, never `403`, so the existence of other
/// tickets is not disclosed.
async fn get_ticket(
    State(state): State<AppState>,
    user: AuthUser,
    path: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<TicketDetail>, ApiError> {
    let Path(id) = path.map_err(validation_from_path_rejection)?;

    let row = load_visible(&state.pool, &user, id).await?;

    Ok(Json(detail_from(&state.pool, row).await?))
}

/// `GET /api/v1/tickets/pending` — the Admin's decision queue (T038, FR-007).
///
/// Always filtered to `PENDING`, regardless of any `status` query parameter.
async fn list_pending(
    State(state): State<AppState>,
    _admin: AdminUser,
    query: Result<Query<TicketListQuery>, QueryRejection>,
) -> Result<Json<Page<TicketSummary>>, ApiError> {
    let Query(query) = query.map_err(validation_from_query_rejection)?;

    let (rows, total) = tickets_db::list_tickets(
        &state.pool,
        TicketScope::All,
        Some(TicketStatus::Pending),
        query.per_page(),
        query.offset(),
    )
    .await?;

    Ok(Json(Page::new(
        rows.into_iter().map(summary_from).collect(),
        total,
        query.page(),
        query.per_page(),
    )))
}

/// `POST /api/v1/tickets/{id}/approve` — `PENDING` to `APPROVED` (T036, FR-012).
async fn approve_ticket(
    State(state): State<AppState>,
    admin: AdminUser,
    path: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<TicketDetail>, ApiError> {
    let Path(id) = path.map_err(validation_from_path_rejection)?;

    let row =
        tickets_db::apply_transition(&state.pool, id, Action::Approve, admin.id, None).await?;

    Ok(Json(detail_from(&state.pool, row).await?))
}

/// `POST /api/v1/tickets/{id}/reject` — `PENDING` to `REJECTED`, reason required (T037).
async fn reject_ticket(
    State(state): State<AppState>,
    admin: AdminUser,
    path: Result<Path<Uuid>, PathRejection>,
    payload: Result<Json<RejectTicketRequest>, JsonRejection>,
) -> Result<Json<TicketDetail>, ApiError> {
    let Path(id) = path.map_err(validation_from_path_rejection)?;
    let Json(request) = payload.map_err(validation_from_json_rejection)?;
    request.validate()?;

    let row = tickets_db::apply_transition(
        &state.pool,
        id,
        Action::Reject,
        admin.id,
        Some(request.reason_trimmed()),
    )
    .await?;

    Ok(Json(detail_from(&state.pool, row).await?))
}

/// `POST /api/v1/tickets/{id}/cancel` — the **owning requester** withdraws a `PENDING` ticket
/// (T047, FR-014).
///
/// Ownership is checked before the transition: anyone who is not the owner gets `404`, so the
/// ticket's existence stays hidden. An Admin may cancel a ticket they own and nothing else —
/// cancellation is not an admin privilege.
async fn cancel_ticket(
    State(state): State<AppState>,
    user: AuthUser,
    path: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<TicketDetail>, ApiError> {
    let Path(id) = path.map_err(validation_from_path_rejection)?;

    let not_found = || ApiError::NotFound("no ticket with that identifier".to_owned());

    let row = tickets_db::get_ticket(&state.pool, id)
        .await?
        .ok_or_else(not_found)?;

    if row.requester_id != user.id {
        return Err(not_found());
    }

    let updated =
        tickets_db::apply_transition(&state.pool, id, Action::Cancel, user.id, None).await?;

    Ok(Json(detail_from(&state.pool, updated).await?))
}

// ---------------------------------------------------------------------------
// Visibility and mapping
// ---------------------------------------------------------------------------

/// `POST /api/v1/tickets/{id}/start-purchase` — `APPROVED` to `IN_PROGRESS` (T042).
async fn start_purchase(
    State(state): State<AppState>,
    admin: AdminUser,
    path: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<TicketDetail>, ApiError> {
    let Path(id) = path.map_err(validation_from_path_rejection)?;

    let row = tickets_db::apply_transition(&state.pool, id, Action::StartPurchase, admin.id, None)
        .await?;

    Ok(Json(detail_from(&state.pool, row).await?))
}

/// `POST /api/v1/tickets/{id}/complete` — `IN_PROGRESS` to `COMPLETED` (T043).
async fn complete_ticket(
    State(state): State<AppState>,
    admin: AdminUser,
    path: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<TicketDetail>, ApiError> {
    let Path(id) = path.map_err(validation_from_path_rejection)?;

    let row =
        tickets_db::apply_transition(&state.pool, id, Action::Complete, admin.id, None).await?;

    Ok(Json(detail_from(&state.pool, row).await?))
}

/// Load a ticket the caller is allowed to see, or `404 NOT_FOUND`.
///
/// Admins may see every ticket; a requester may see only their own.
pub(crate) async fn load_visible(
    pool: &PgPool,
    user: &AuthUser,
    id: Uuid,
) -> Result<TicketRow, ApiError> {
    match tickets_db::get_ticket(pool, id).await? {
        Some(row) if user.is_admin() || row.requester_id == user.id => Ok(row),
        _ => Err(ApiError::NotFound(
            "no ticket with that identifier".to_owned(),
        )),
    }
}

fn requester_ref(row: &TicketRow) -> RequesterRef {
    RequesterRef {
        id: row.requester_id,
        display_name: row.requester_display_name.clone(),
    }
}

fn summary_from(row: TicketRow) -> TicketSummary {
    let requester = requester_ref(&row);

    TicketSummary {
        id: row.id,
        item_name: row.item_name,
        price_idr: row.price_idr,
        priority: row.priority,
        status: row.status,
        requester,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}

fn history_from(row: HistoryRow) -> HistoryEntryDto {
    HistoryEntryDto {
        id: row.id,
        from_status: row.from_status,
        to_status: row.to_status,
        actor: RequesterRef {
            id: row.actor_id,
            display_name: row.actor_display_name,
        },
        note: row.note,
        created_at: row.created_at,
    }
}

/// Build the full detail response, loading history oldest-first (FR-008, FR-016).
pub(crate) async fn detail_from(pool: &PgPool, row: TicketRow) -> Result<TicketDetail, ApiError> {
    let history = tickets_db::load_history(pool, row.id).await?;
    let requester = requester_ref(&row);

    Ok(TicketDetail {
        id: row.id,
        item_name: row.item_name,
        price_idr: row.price_idr,
        priority: row.priority,
        reason: row.reason,
        rejection_reason: row.rejection_reason,
        status: row.status,
        requester,
        created_at: row.created_at,
        updated_at: row.updated_at,
        history: history.into_iter().map(history_from).collect(),
    })
}
