# FamilyDesk Backend

Family purchase request ticketing system. Family members (wife and children) submit purchase
requests; the father (Admin) reviews, approves, rejects, purchases, and completes them.
Requesters track only their own tickets.

**Stack**: Rust 2024 · Axum 0.8 · Tokio · PostgreSQL 17 · SQLx 0.8 · Argon2id · JWT

REST API only — there is no frontend.

## Status

All five user stories are implemented: submit and track, Admin decisions, purchase through
completion, requester cancellation, and the audit trail.

## Quick start

### 1. PostgreSQL 17

The database lives on the VPS. Confirm it is reachable from your machine:

```bash
psql "$DATABASE_URL" -c 'select version();'
```

If that fails, check on the server that `listen_addresses` covers your address and that
`pg_hba.conf` allows your IP.

### 2. Toolchain

```bash
rustc --version          # 1.100+ (edition 2024)
cargo install sqlx-cli --no-default-features --features postgres,rustls
```

### 3. Configuration

```bash
cp .env.example .env
```

Then fill `.env` with the real values. It is git-ignored — never commit it.

### 4. Migrate and run

```bash
sqlx database create
sqlx migrate run
cargo run
```

Migrations are idempotent: re-running `sqlx migrate run` is a no-op. The second migration
seeds three development accounts.

```bash
curl -s localhost:3000/healthz
# {"database":"ok","status":"ok"}
```

## Environment variables

| Variable | Required | Default | Purpose |
| --- | --- | --- | --- |
| `DATABASE_URL` | yes | — | PostgreSQL 17 connection string |
| `JWT_SECRET` | yes | — | HS256 signing key, **at least 32 bytes** |
| `JWT_TTL_SECS` | no | `86400` | Token lifetime in seconds |
| `RUST_LOG` | no | `info` | `tracing` filter, e.g. `hello_axum=debug` |
| `TEST_DATABASE_URL` | tests only | — | Separate database used by `cargo test` |

The service fails fast with a clear message when a required variable is missing or
`JWT_SECRET` is too short. Values are never logged, and `Config`'s `Debug` redacts them.

## Seeded accounts

Created by `migrations/0002_seed_users.sql`. Development credentials only.

| Username | Password | Role | Display name |
| --- | --- | --- | --- |
| `admin` | `dev-password-admin` | `ADMIN` | Dad |
| `alice` | `dev-password-alice` | `REQUESTER` | Alice |
| `bob` | `dev-password-bob` | `REQUESTER` | Bob |

Passwords are stored as Argon2id PHC strings. No plaintext password exists anywhere in the
repository or the database.

## Project layout

```text
Cargo.toml  .env.example  README.md
migrations/
  0001_init.sql          enums, tables, constraints, indexes, triggers, grants
  0002_seed_users.sql    the three development accounts
src/
  main.rs                config → pool → serve
  lib.rs                 `app()`, `init_tracing()`
  config.rs              environment loading and validation
  state.rs               AppState { pool, jwt_secret, token_ttl }
  error.rs               ApiError and the closed error-code set
  auth/                  password.rs, jwt.rs, extractor.rs
  domain/                role.rs, status.rs, ticket.rs, transition.rs
  db/                    users.rs, tickets.rs
  api/                   mod.rs, dto.rs, auth.rs, tickets.rs
tests/
  common/mod.rs          schema-per-test harness + live HTTP server
  transitions.rs         unit table + HTTP-level transition enforcement
  validation.rs          input and rejection-reason rules
  authz.rs               role scoping and cross-user isolation
  api_auth.rs            login and unauthenticated surface
  history.rs             audit trail completeness and ordering
```

## API reference

### Conventions

**Base path** `/api/v1` · **Content type** `application/json; charset=utf-8`

**Authentication** — protected endpoints need
`Authorization: Bearer <token>`. Tokens are HS256 JWTs with `sub` (user UUID), `role`, `iat`,
and `exp`.

**Roles**

| Role | Can do |
| --- | --- |
| `ADMIN` | List every ticket, see the pending queue, approve, reject, start purchase, complete |
| `REQUESTER` | Create tickets, list and read **only their own**, cancel their own while pending |

**Error envelope** — every non-2xx response has this shape:

```json
{
  "error": {
    "code": "VALIDATION_ERROR",
    "message": "validation failed: price_idr must be greater than 0",
    "details": [{ "field": "price_idr", "issue": "must be greater than 0" }]
  }
}
```

`details` appears only for `VALIDATION_ERROR`. The code set is closed:

| Code | HTTP | Meaning |
| --- | --- | --- |
| `VALIDATION_ERROR` | 400 | Malformed or missing input |
| `UNAUTHENTICATED` | 401 | Missing, malformed, or expired credentials |
| `INVALID_CREDENTIALS` | 401 | Login username/password mismatch |
| `FORBIDDEN` | 403 | Caller's role is not permitted |
| `NOT_FOUND` | 404 | No such ticket, **or** not visible to this caller |
| `INVALID_TRANSITION` | 409 | Action not allowed from the ticket's current status |
| `INTERNAL_ERROR` | 500 | Unexpected failure; no internal detail is returned |

**Pagination** — list endpoints accept `?page=<int>&per_page=<int>` (default `1` / `20`,
`per_page` clamped `1..=100`) and return `{ "data": [...], "meta": { page, per_page, total,
total_pages } }`, ordered `created_at DESC, id DESC`.

**Objects**

`TicketSummary`

```json
{
  "id": "a1b2c3d4-e5f6-4a7b-8c9d-0e1f2a3b4c5d",
  "item_name": "Lego Star Wars",
  "price_idr": 450000,
  "priority": "MEDIUM",
  "status": "PENDING",
  "requester": { "id": "3f2b1c4d-...", "display_name": "Bob" },
  "created_at": "2026-12-15T08:05:00Z",
  "updated_at": "2026-12-15T08:05:00Z"
}
```

`TicketDetail` — `TicketSummary` plus `reason`, `rejection_reason`, and `history`:

```json
{
  "id": "a1b2c3d4-e5f6-4a7b-8c9d-0e1f2a3b4c5d",
  "item_name": "Lego Star Wars",
  "price_idr": 450000,
  "priority": "MEDIUM",
  "reason": "Birthday gift",
  "rejection_reason": null,
  "status": "APPROVED",
  "requester": { "id": "3f2b1c4d-...", "display_name": "Bob" },
  "created_at": "2026-12-15T08:05:00Z",
  "updated_at": "2026-12-15T09:10:00Z",
  "history": [
    {
      "id": "h1...",
      "from_status": null,
      "to_status": "PENDING",
      "actor": { "id": "3f2b1c4d-...", "display_name": "Bob" },
      "note": null,
      "created_at": "2026-12-15T08:05:00Z"
    },
    {
      "id": "h2...",
      "from_status": "PENDING",
      "to_status": "APPROVED",
      "actor": { "id": "9a8b7c6d-...", "display_name": "Dad" },
      "note": null,
      "created_at": "2026-12-15T09:10:00Z"
    }
  ]
}
```

`history` is oldest-first. A `null` `from_status` marks the creation entry.

---

### 1. `GET /healthz`

Public readiness probe.

```bash
curl -s localhost:3000/healthz
```

```json
{ "status": "ok", "database": "ok" }
```

`503` with `INTERNAL_ERROR` when the database is unreachable.

---

### 2. `POST /api/v1/auth/login`

Public. Exchanges credentials for a bearer token.

```bash
curl -s -X POST localhost:3000/api/v1/auth/login \
  -H 'content-type: application/json' \
  -d '{"username":"bob","password":"dev-password-bob"}'
```

```json
{
  "token": "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9...",
  "expires_at": "2026-12-16T08:05:00Z",
  "user": {
    "id": "3f2b1c4d-e5f6-4a7b-8c9d-0e1f2a3b4c5d",
    "username": "bob",
    "display_name": "Bob",
    "role": "REQUESTER",
    "created_at": "2026-12-15T08:00:00Z"
  }
}
```

Username matching is case-insensitive. An unknown username and a wrong password both return
the identical `401 INVALID_CREDENTIALS`.

| Status | When |
| --- | --- |
| 400 | `username` or `password` missing/empty |
| 401 | Bad credentials (same answer either way) |

---

### 3. `POST /api/v1/tickets`

Any authenticated user. Creates a ticket owned by the caller, in `PENDING`.

```bash
curl -s -X POST localhost:3000/api/v1/tickets \
  -H "authorization: Bearer $TOKEN" \
  -H 'content-type: application/json' \
  -d '{"item_name":"Lego Star Wars","price_idr":450000,"priority":"MEDIUM","reason":"Birthday gift"}'
```

**201** — `TicketDetail` with exactly one history entry (`null → PENDING`).

| Field | Rule |
| --- | --- |
| `item_name` | required, trimmed 1–200 characters |
| `price_idr` | required integer, `> 0` (whole rupiah) |
| `priority` | one of `LOW`, `MEDIUM`, `HIGH` |
| `reason` | required, trimmed 1–1000 characters |

`400 VALIDATION_ERROR` when any rule fails; nothing is written.

---

### 4. `GET /api/v1/tickets`

Any authenticated user. Scope is decided by role: a `REQUESTER` sees only their own tickets,
an `ADMIN` sees every ticket.

```bash
curl -s "localhost:3000/api/v1/tickets?status=PENDING&page=1&per_page=20" \
  -H "authorization: Bearer $TOKEN"
```

```json
{
  "data": [ /* TicketSummary */ ],
  "meta": { "page": 1, "per_page": 20, "total": 1, "total_pages": 1 }
}
```

Query parameters (all optional): `status` (one of the six statuses), `page` (≥ 1),
`per_page` (1–100). A requester who owns nothing gets `200` with an empty `data` array.

---

### 5. `GET /api/v1/tickets/{id}`

Owner or Admin. Returns `TicketDetail` including the full ordered history.

```bash
curl -s "localhost:3000/api/v1/tickets/$TICKET_ID" -H "authorization: Bearer $TOKEN"
```

| Status | When |
| --- | --- |
| 400 | `id` is not a UUID |
| 404 | No such ticket, **or** caller is a requester who does not own it |

A requester opening someone else's ticket gets `404`, never `403`, so the existence of other
tickets is not disclosed.

---

### 6. `GET /api/v1/tickets/pending`

Admin only. The decision queue: every ticket currently `PENDING`. Always filtered to
`PENDING`, regardless of any `status` parameter.

```bash
curl -s "localhost:3000/api/v1/tickets/pending" -H "authorization: Bearer $ADMIN_TOKEN"
```

```json
{
  "data": [ /* TicketSummary, all PENDING */ ],
  "meta": { "page": 1, "per_page": 20, "total": 2, "total_pages": 1 }
}
```

`403 FORBIDDEN` for a `REQUESTER`.

---

### 7. `POST /api/v1/tickets/{id}/approve`

Admin only. `PENDING` → `APPROVED`. No request body.

```bash
curl -s -X POST "localhost:3000/api/v1/tickets/$TICKET_ID/approve" \
  -H "authorization: Bearer $ADMIN_TOKEN"
```

**200** — `TicketDetail` with `status: "APPROVED"` and a new history entry.

| Status | When |
| --- | --- |
| 403 | Caller is a `REQUESTER` |
| 404 | No such ticket |
| 409 | Current status is not `PENDING` |

---

### 8. `POST /api/v1/tickets/{id}/reject`

Admin only. `PENDING` → `REJECTED`. **A non-empty reason is required.**

```bash
curl -s -X POST "localhost:3000/api/v1/tickets/$TICKET_ID/reject" \
  -H "authorization: Bearer $ADMIN_TOKEN" \
  -H 'content-type: application/json' \
  -d '{"reason":"Not this month, we already bought a gift."}'
```

**200** — `TicketDetail` with `status: "REJECTED"`, `rejection_reason` set, and the reason
also in the history `note`. The reason is stored trimmed.

| Status | When |
| --- | --- |
| 400 | `reason` missing, empty, or whitespace-only |
| 403 | Caller is a `REQUESTER` |
| 404 | No such ticket |
| 409 | Current status is not `PENDING` |

---

### 9. `POST /api/v1/tickets/{id}/start-purchase`

Admin only. `APPROVED` → `IN_PROGRESS`. No request body.

```bash
curl -s -X POST "localhost:3000/api/v1/tickets/$TICKET_ID/start-purchase" \
  -H "authorization: Bearer $ADMIN_TOKEN"
```

**200** — `TicketDetail` with `status: "IN_PROGRESS"`.

| Status | When |
| --- | --- |
| 403 | Caller is a `REQUESTER` |
| 404 | No such ticket |
| 409 | Current status is not `APPROVED` |

---

### 10. `POST /api/v1/tickets/{id}/complete`

Admin only. `IN_PROGRESS` → `COMPLETED`. No request body.

```bash
curl -s -X POST "localhost:3000/api/v1/tickets/$TICKET_ID/complete" \
  -H "authorization: Bearer $ADMIN_TOKEN"
```

**200** — `TicketDetail` with `status: "COMPLETED"`.

| Status | When |
| --- | --- |
| 403 | Caller is a `REQUESTER` |
| 404 | No such ticket |
| 409 | Current status is not `IN_PROGRESS` |

---

### 11. `POST /api/v1/tickets/{id}/cancel`

Owning requester only. `PENDING` → `CANCELLED`. No request body.

```bash
curl -s -X POST "localhost:3000/api/v1/tickets/$TICKET_ID/cancel" \
  -H "authorization: Bearer $TOKEN"
```

**200** — `TicketDetail` with `status: "CANCELLED"`.

| Status | When |
| --- | --- |
| 404 | No such ticket, **or** caller does not own it |
| 409 | Current status is not `PENDING` |

Cancellation is not an admin privilege: an Admin acting on someone else's ticket gets `404`.
An Admin may cancel a ticket they own.

---

## Ticket lifecycle

```text
                    ┌── approve ──► APPROVED ── start-purchase ──► IN_PROGRESS ── complete ──► COMPLETED
                    │
   (create) ──► PENDING ── reject (reason required) ──► REJECTED
                    │
                    └── cancel (owner) ──► CANCELLED
```

`COMPLETED`, `REJECTED`, and `CANCELLED` are terminal: they admit no action.

The full matrix, as the tests assert it:

| Current | approve | reject | start-purchase | complete | cancel |
| --- | --- | --- | --- | --- | --- |
| `PENDING` | 200 | 200 | 409 | 409 | 200 (owner) |
| `APPROVED` | 409 | 409 | 200 | 409 | 409 |
| `IN_PROGRESS` | 409 | 409 | 409 | 200 | 409 |
| `COMPLETED` | 409 | 409 | 409 | 409 | 409 |
| `REJECTED` | 409 | 409 | 409 | 409 | 409 |
| `CANCELLED` | 409 | 409 | 409 | 409 | 409 |

Admin-only columns return `403` instead of `409` when the caller is a `REQUESTER`.

The whole table lives in exactly one function,
`src/domain/transition.rs::next_status`. Persistence applies it with a compare-and-swap
`UPDATE ... WHERE status = <expected>`, so a refused or losing change writes nothing — no
status change and no history row.

## Testing

```bash
cargo build
cargo clippy --all-targets -- -D warnings
cargo test
```

`cargo test` gives each test binary its own throwaway **schema** on `TEST_DATABASE_URL`, so
runs never collide and only `CREATE` rights are needed. When `TEST_DATABASE_URL` is unset the
database-backed tests skip with a printed reason instead of failing.

| File | Covers |
| --- | --- |
| `tests/transitions.rs` | The 30-pair table, plus HTTP enforcement of every valid and invalid move |
| `tests/validation.rs` | Input rules, reject-without-reason, pagination clamping |
| `tests/authz.rs` | Requester denied admin actions; cross-user reads return 404 |
| `tests/api_auth.rs` | Login, token handling, unauthenticated surface |
| `tests/history.rs` | Audit completeness, ordering, and concurrent-approval safety |

## Security notes

- Passwords are Argon2id PHC strings (`m=19456, t=2, p=1`). A `CHECK` constraint refuses any
  `password_hash` that is not `$argon2...`.
- No response type carries a password or a hash, and no request body is logged.
- `DATABASE_URL` and `JWT_SECRET` come only from the environment; `.env` is git-ignored and
  `.env.example` holds placeholders.
- The migration creates a least-privilege `familydesk_app` role: no `DELETE` anywhere, and
  `ticket_history` is insert-only.
- Requester ids are never trusted from the client; ownership comes from the bearer token.

## Out of scope

WhatsApp notifications, ticket comments, budget tracking, Redis, and any frontend or client
application.
