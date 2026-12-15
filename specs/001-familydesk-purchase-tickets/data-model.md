# Data Model: FamilyDesk Purchase Request Ticketing

**Feature**: `001-familydesk-purchase-tickets`
**Date**: 2026-12-15
**Storage**: PostgreSQL 17 (requested)

---

## Enumerated types

```sql
CREATE TYPE user_role       AS ENUM ('ADMIN', 'REQUESTER');
CREATE TYPE ticket_priority AS ENUM ('LOW', 'MEDIUM', 'HIGH');
CREATE TYPE ticket_status   AS ENUM ('PENDING', 'APPROVED', 'REJECTED',
                                     'CANCELLED', 'IN_PROGRESS', 'COMPLETED');
```

Enum ordering is irrelevant; only membership matters.

---

## Entity: `users`

A family member who can sign in.

| Column | Type | Constraints | Notes |
| --- | --- | --- | --- |
| `id` | `UUID` | PK, default `gen_random_uuid()` | Stable identity |
| `username` | `TEXT` | NOT NULL, UNIQUE, `btrim(username) <> ''` | Sign-in handle |
| `password_hash` | `TEXT` | NOT NULL, `password_hash LIKE '$argon2%'` | Argon2id PHC string, never plaintext (FR-018) |
| `display_name` | `TEXT` | NOT NULL, `btrim(display_name) <> ''` | Human label in the UI |
| `role` | `user_role` | NOT NULL | Exactly one of Admin / Requester (FR-002) |
| `created_at` | `TIMESTAMPTZ` | NOT NULL, default `now()` | |
| `updated_at` | `TIMESTAMPTZ` | NOT NULL, default `now()` | Maintained by trigger |

**Validation**: `username` 3–50 chars, matched case-insensitively on login
(`lower(username)` is indexed unique). No password column is ever returned by any query.

---

## Entity: `tickets`

A purchase request.

| Column | Type | Constraints | Notes |
| --- | --- | --- | --- |
| `id` | `UUID` | PK, default `gen_random_uuid()` | |
| `item_name` | `TEXT` | NOT NULL, 1–200 chars after trim | e.g. `"Lego Star Wars"` |
| `price_idr` | `BIGINT` | NOT NULL, `price_idr > 0` | Whole rupiah (FR-004); no cents |
| `priority` | `ticket_priority` | NOT NULL | Label only, no queue effect |
| `reason` | `TEXT` | NOT NULL, 1–1000 chars after trim | Requester's justification |
| `rejection_reason` | `TEXT` | NULL unless rejected | Required when `status = 'REJECTED'` (FR-015, R8) |
| `requester_id` | `UUID` | NOT NULL, FK → `users(id)` ON DELETE RESTRICT | Owner (FR-005) |
| `status` | `ticket_status` | NOT NULL, default `'PENDING'` | FR-005 |
| `created_at` | `TIMESTAMPTZ` | NOT NULL, default `now()` | |
| `updated_at` | `TIMESTAMPTZ` | NOT NULL, default `now()` | Maintained by trigger |

**Table-level checks**

```sql
CHECK (price_idr > 0)
CHECK (btrim(item_name) <> '')
CHECK (btrim(reason) <> '')
CHECK (status <> 'REJECTED'
       OR (rejection_reason IS NOT NULL AND btrim(rejection_reason) <> ''))
CHECK (status =  'REJECTED' OR rejection_reason IS NULL)
```

The last two together make "rejected if and only if a reason is present" a storage
invariant.

**Indexes**

- `idx_tickets_requester_created ON (requester_id, created_at DESC, id DESC)` — the
  requester's list (FR-006).
- `idx_tickets_status_created ON (status, created_at DESC, id DESC)` — the pending queue
  (FR-007) and status filters.
- `idx_tickets_created ON (created_at DESC, id DESC)` — the Admin's unfiltered list.

---

## Entity: `ticket_history`

An immutable record of one applied status change. Insert-only; no `UPDATE` or `DELETE`
grants exist for the application role.

| Column | Type | Constraints | Notes |
| --- | --- | --- | --- |
| `id` | `UUID` | PK, default `gen_random_uuid()` | |
| `ticket_id` | `UUID` | NOT NULL, FK → `tickets(id)` ON DELETE CASCADE | |
| `from_status` | `ticket_status` | NULL | NULL only for the creation entry |
| `to_status` | `ticket_status` | NOT NULL | |
| `actor_id` | `UUID` | NOT NULL, FK → `users(id)` ON DELETE RESTRICT | Who acted (FR-016) |
| `note` | `TEXT` | NULL | Rejection reason when relevant |
| `created_at` | `TIMESTAMPTZ` | NOT NULL, default `now()` | When |

**Indexes**

- `idx_history_ticket_created ON (ticket_id, created_at ASC, id ASC)` — chronological
  detail view (FR-008).

**Invariant**: `from_status IS DISTINCT FROM to_status` — a no-op change is not a history
entry.

---

## Relationships

```text
users 1 ────< tickets            (requester_id, ON DELETE RESTRICT)
users 1 ────< ticket_history     (actor_id,     ON DELETE RESTRICT)
tickets 1 ──< ticket_history     (ticket_id,    ON DELETE CASCADE)
```

Cardinality: a user owns zero or more tickets; a ticket belongs to exactly one user and has
one or more history entries.

---

## State machine

The single authoritative definition lives in
`familydesk-backend/src/domain/transition.rs` (R6). Identical table:

| Action | From | To | Who | Precondition |
| --- | --- | --- | --- | --- |
| `Approve` | `PENDING` | `APPROVED` | Admin | — |
| `Reject` | `PENDING` | `REJECTED` | Admin | `rejection_reason` non-empty |
| `StartPurchase` | `APPROVED` | `IN_PROGRESS` | Admin | — |
| `Complete` | `IN_PROGRESS` | `COMPLETED` | Admin | — |
| `Cancel` | `PENDING` | `CANCELLED` | Owning Requester | `requester_id` = caller |

```text
                    ┌── Approve ──► APPROVED ── StartPurchase ──► IN_PROGRESS ── Complete ──► COMPLETED
                    │
   (create) ───► PENDING ── Reject(reason) ──► REJECTED
                    │
                    └── Cancel ──► CANCELLED
```

Everything else — every `(state, action)` pair absent from the table, including any
transition out of a terminal state — is **refused** with `409 INVALID_TRANSITION` and
leaves the ticket and its history untouched (FR-011, SC-002).

**Terminal states**: `COMPLETED`, `REJECTED`, `CANCELLED` admit no action.

**Concurrency**: applied with a compare-and-swap guard
`UPDATE ... WHERE id = $1 AND status = $expected`. Zero affected rows → `409`, transaction
rolled back (R6).

---

## Validation rules (derived from requirements)

| Field | Rule | Requirement |
| --- | --- | --- |
| `username` | required, 3–50 chars, case-insensitive unique | FR-001 |
| `password` | required, min 8 chars, never stored or logged | FR-018 |
| `item_name` | required, trimmed non-empty, ≤ 200 chars | FR-004 |
| `price_idr` | required, integer, `> 0` | FR-004 |
| `priority` | required, one of `LOW`/`MEDIUM`/`HIGH` | FR-004 |
| `reason` | required, trimmed non-empty, ≤ 1000 chars | FR-004 |
| `rejection_reason` | required when rejecting, trimmed non-empty, ≤ 1000 chars | FR-015 |
| `page` | optional, integer ≥ 1, default 1 | R10 |
| `per_page` | optional, integer 1–100, default 20 | R10 |
| `status` (filter) | optional, one of the six statuses | FR-007 |

---

## Database roles and grants (least privilege)

Two roles in the migration:

- `familydesk_app` — `SELECT`/`INSERT`/`UPDATE` on `tickets`, `SELECT`/`INSERT` on
  `ticket_history`, `SELECT` on `users`. **No** `DELETE` anywhere, **no** `UPDATE` on
  history.
- `familydesk_migrator` — owns the schema; used only by `sqlx migrate run`.

---

## Seed data

`migrations/0002_seed_users.sql` inserts three accounts (R13):

| username | role | purpose |
| --- | --- | --- |
| `admin` | `ADMIN` | The father |
| `alice` | `REQUESTER` | Wife |
| `bob` | `REQUESTER` | Child, used as the "other requester" in authorization tests |

Middleware example ticket: `Lego Star Wars`, `450000` IDR, `MEDIUM`,
reason `Birthday gift`, owner `bob`, status `PENDING`.
