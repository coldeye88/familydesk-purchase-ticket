# API Contract: FamilyDesk Purchase Request Ticketing

**Version**: `v1`
**Base URL**: `/api/v1`
**Content type**: `application/json; charset=utf-8` for all request and response bodies

Every endpoint below is part of the MVP contract. Nothing outside it is implemented.

---

## Conventions

### Authentication

Protected endpoints require a bearer token:

```http
Authorization: Bearer <jwt>
```

The token is an HS256 JWT with `sub` (user UUID), `role` (`ADMIN` | `REQUESTER`), `iat`,
`exp` (24 h). Missing, malformed, or expired credentials produce `401 UNAUTHENTICATED`.

### Roles

| Role | Description |
| --- | --- |
| `ADMIN` | The father. Reviews, approves, rejects, purchases, completes. Sees all tickets. |
| `REQUESTER` | Wife and children. Creates, tracks, and cancels their own tickets. |

### Error envelope

Every non-2xx response has this body:

```json
{
  "error": {
    "code": "INVALID_TRANSITION",
    "message": "Ticket is COMPLETED; only PENDING tickets can be approved.",
    "details": [
      { "field": "status", "issue": "expected PENDING, found COMPLETED" }
    ]
  }
}
```

`details` is optional and present only for `VALIDATION_ERROR`. `code` is a closed set:

| `code` | HTTP | Meaning |
| --- | --- | --- |
| `VALIDATION_ERROR` | 400 | Malformed or missing input |
| `UNAUTHENTICATED` | 401 | Missing, malformed, or expired credentials |
| `INVALID_CREDENTIALS` | 401 | Login username/password mismatch |
| `FORBIDDEN` | 403 | Caller's role is not permitted |
| `NOT_FOUND` | 404 | No such ticket, **or** not visible to this caller |
| `INVALID_TRANSITION` | 409 | Action not allowed from the ticket's current status |
| `INTERNAL_ERROR` | 500 | Unexpected failure; no internal detail is returned |

> **Non-leak rule (FR-009)**: a requester opening a ticket they do not own receives
> `404 NOT_FOUND`, never `403`, so the existence of other tickets is not disclosed.

### Pagination

List endpoints accept `?page=<int>&per_page=<int>` (defaults `1` / `20`, `per_page` clamped
`1..=100`) and return:

```json
{
  "data": [ /* items */ ],
  "meta": { "page": 1, "per_page": 20, "total": 37, "total_pages": 2 }
}
```

Ordering is `created_at DESC, id DESC` everywhere.

### Shared objects

**User**

```json
{
  "id": "3f2b1c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d",
  "username": "bob",
  "display_name": "Bob",
  "role": "REQUESTER",
  "created_at": "2026-12-15T08:00:00Z"
}
```

**TicketSummary**

```json
{
  "id": "a1b2c3d4-e5f6-4a7b-8c9d-0e1f2a3b4c5d",
  "item_name": "Lego Star Wars",
  "price_idr": 450000,
  "priority": "MEDIUM",
  "status": "PENDING",
  "requester": { "id": "3f2b...c5d", "display_name": "Bob" },
  "created_at": "2026-12-15T08:05:00Z",
  "updated_at": "2026-12-15T08:05:00Z"
}
```

**TicketDetail** — `TicketSummary` plus `reason`, `rejection_reason` (nullable), and
`history`:

```json
{
  "id": "a1b2c3d4-e5f6-4a7b-8c9d-0e1f2a3b4c5d",
  "item_name": "Lego Star Wars",
  "price_idr": 450000,
  "priority": "MEDIUM",
  "reason": "Birthday gift",
  "rejection_reason": null,
  "status": "APPROVED",
  "requester": { "id": "3f2b...c5d", "display_name": "Bob" },
  "created_at": "2026-12-15T08:05:00Z",
  "updated_at": "2026-12-15T09:10:00Z",
  "history": [
    {
      "id": "h1...",
      "from_status": null,
      "to_status": "PENDING",
      "actor": { "id": "3f2b...c5d", "display_name": "Bob" },
      "note": null,
      "created_at": "2026-12-15T08:05:00Z"
    },
    {
      "id": "h2...",
      "from_status": "PENDING",
      "to_status": "APPROVED",
      "actor": { "id": "9a8b...c1d", "display_name": "Dad" },
      "note": null,
      "created_at": "2026-12-15T09:10:00Z"
    }
  ]
}
```

`history` is oldest-first.

---

## 1. `POST /api/v1/auth/login`

Public. Exchanges credentials for a bearer token.

**Request**

```json
{ "username": "bob", "password": "dev-password-bob" }
```

**200**

```json
{
  "token": "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9...",
  "expires_at": "2026-12-16T08:05:00Z",
  "user": {
    "id": "3f2b1c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d",
    "username": "bob",
    "display_name": "Bob",
    "role": "REQUESTER",
    "created_at": "2026-12-15T08:00:00Z"
  }
}
```

**Errors**

| Status | Code | When |
| --- | --- | --- |
| 400 | `VALIDATION_ERROR` | `username` or `password` missing/empty |
| 401 | `INVALID_CREDENTIALS` | Unknown user **or** wrong password (same response both ways) |

---

## 2. `POST /api/v1/tickets`

Any authenticated user (FR-004). Creates a ticket owned by the caller, in `PENDING`.

**Request**

```json
{
  "item_name": "Lego Star Wars",
  "price_idr": 450000,
  "priority": "MEDIUM",
  "reason": "Birthday gift"
}
```

**201** — `TicketDetail` whose `history` holds exactly one entry (`null` → `PENDING`).

**Errors**

| Status | Code | When |
| --- | --- | --- |
| 400 | `VALIDATION_ERROR` | `item_name` empty/too long, `price_idr` ≤ 0, `priority` not in enum, `reason` empty/too long |
| 401 | `UNAUTHENTICATED` | No valid token |

---

## 3. `GET /api/v1/tickets`

Any authenticated user (FR-006, FR-007). Scope is decided by role:

- `REQUESTER` — only tickets where `requester_id` = caller.
- `ADMIN` — every ticket.

**Query parameters**

| Name | Type | Default | Rules |
| --- | --- | --- | --- |
| `status` | enum | *(none)* | One of the six statuses; omitting it means no filter |
| `page` | int | `1` | ≥ 1 |
| `per_page` | int | `20` | 1–100 |

**200**

```json
{
  "data": [ /* TicketSummary */ ],
  "meta": { "page": 1, "per_page": 20, "total": 1, "total_pages": 1 }
}
```

**Notes**

- A requester who owns nothing gets `200` with an empty `data` array, not an error.
- A requester passing `status` still sees only their own tickets.

**Errors**: `400 VALIDATION_ERROR` (bad `status`/`page`/`per_page`), `401 UNAUTHENTICATED`.

---

## 4. `GET /api/v1/tickets/{id}`

Owner **or** Admin (FR-008, FR-009). Returns the ticket with its full ordered history.

**200** — `TicketDetail`.

**Errors**

| Status | Code | When |
| --- | --- | --- |
| 401 | `UNAUTHENTICATED` | No valid token |
| 404 | `NOT_FOUND` | No such id, **or** caller is a requester who does not own it |
| 400 | `VALIDATION_ERROR` | `id` is not a UUID |

---

## 5. `GET /api/v1/tickets/pending`

Admin only (FR-007). The decision queue: all tickets whose status is `PENDING`, from every
requester.

**200** — same envelope as §3, always filtered to `PENDING`.

**Errors**

| Status | Code | When |
| --- | --- | --- |
| 401 | `UNAUTHENTICATED` | No valid token |
| 403 | `FORBIDDEN` | Caller is a `REQUESTER` |

---

## 6. `POST /api/v1/tickets/{id}/approve`

Admin only (FR-010, FR-012). `PENDING` → `APPROVED`.

**Request** — no body (an empty JSON object is accepted and ignored).

**200** — `TicketDetail` with `status: "APPROVED"` and a new history entry.

**Errors**

| Status | Code | When |
| --- | --- | --- |
| 401 | `UNAUTHENTICATED` | No valid token |
| 403 | `FORBIDDEN` | Caller is a `REQUESTER` |
| 404 | `NOT_FOUND` | No such ticket |
| 409 | `INVALID_TRANSITION` | Current status is not `PENDING` |

---

## 7. `POST /api/v1/tickets/{id}/reject`

Admin only (FR-010, FR-013, FR-015). `PENDING` → `REJECTED`. A non-empty reason is
**required**.

**Request**

```json
{ "reason": "Not this month, we already bought a gift." }
```

**200** — `TicketDetail` with `status: "REJECTED"` and `rejection_reason` set.

**Errors**

| Status | Code | When |
| --- | --- | --- |
| 400 | `VALIDATION_ERROR` | `reason` missing, empty, or whitespace-only |
| 401 | `UNAUTHENTICATED` | No valid token |
| 403 | `FORBIDDEN` | Caller is a `REQUESTER` |
| 404 | `NOT_FOUND` | No such ticket |
| 409 | `INVALID_TRANSITION` | Current status is not `PENDING` |

---

## 8. `POST /api/v1/tickets/{id}/start-purchase`

Admin only (FR-010, FR-013). `APPROVED` → `IN_PROGRESS`.

**Request** — no body.

**200** — `TicketDetail` with `status: "IN_PROGRESS"`.

**Errors**

| Status | Code | When |
| --- | --- | --- |
| 401 | `UNAUTHENTICATED` | No valid token |
| 403 | `FORBIDDEN` | Caller is a `REQUESTER` |
| 404 | `NOT_FOUND` | No such ticket |
| 409 | `INVALID_TRANSITION` | Current status is not `APPROVED` |

---

## 9. `POST /api/v1/tickets/{id}/complete`

Admin only (FR-010, FR-013). `IN_PROGRESS` → `COMPLETED`.

**Request** — no body.

**200** — `TicketDetail` with `status: "COMPLETED"`.

**Errors**

| Status | Code | When |
| --- | --- | --- |
| 401 | `UNAUTHENTICATED` | No valid token |
| 403 | `FORBIDDEN` | Caller is a `REQUESTER` |
| 404 | `NOT_FOUND` | No such ticket |
| 409 | `INVALID_TRANSITION` | Current status is not `IN_PROGRESS` |

---

## 10. `POST /api/v1/tickets/{id}/cancel`

Owning Requester only, and only while `PENDING` (FR-014). `PENDING` → `CANCELLED`.

**Request** — no body.

**200** — `TicketDetail` with `status: "CANCELLED"`.

**Errors**

| Status | Code | When |
| --- | --- | --- |
| 401 | `UNAUTHENTICATED` | No valid token |
| 404 | `NOT_FOUND` | No such ticket, **or** caller does not own it |
| 409 | `INVALID_TRANSITION` | Current status is not `PENDING` |

> An `ADMIN` cancelling someone else's ticket is **not** a permitted action (FR-014 is
> requester-only). An Admin cancelling their own pending ticket is allowed; it is their
> own ticket.

---

## 11. `GET /healthz`

Public readiness probe.

**200**

```json
{ "status": "ok", "database": "ok" }
```

**503** — `{"error":{"code":"INTERNAL_ERROR","message":"database unavailable"}}`

---

## Full transition matrix (contract-level guarantee)

| Current status | approve | reject | start-purchase | complete | cancel |
| --- | --- | --- | --- | --- | --- |
| `PENDING` | 200 | 200 | 409 | 409 | 200 (owner) |
| `APPROVED` | 409 | 409 | 200 | 409 | 409 |
| `IN_PROGRESS` | 409 | 409 | 409 | 200 | 409 |
| `COMPLETED` | 409 | 409 | 409 | 409 | 409 |
| `REJECTED` | 409 | 409 | 409 | 409 | 409 |
| `CANCELLED` | 409 | 409 | 409 | 409 | 409 |

Admin-only columns return `403 FORBIDDEN` instead of `409` when the caller is a
`REQUESTER`. This matrix is the test oracle for the transition suite.

---

## Status codes summary

| Code | Used for |
| --- | --- |
| 200 | Successful read or transition |
| 201 | Ticket created |
| 400 | `VALIDATION_ERROR` |
| 401 | `UNAUTHENTICATED`, `INVALID_CREDENTIALS` |
| 403 | `FORBIDDEN` |
| 404 | `NOT_FOUND` |
| 409 | `INVALID_TRANSITION` |
| 500 | `INTERNAL_ERROR` |
| 503 | Database unavailable on `/healthz` |
