---

description: "Task list for FamilyDesk Purchase Request Ticketing backend MVP"
---

# Tasks: FamilyDesk Purchase Request Ticketing

**Input**: Design documents from `/specs/001-familydesk-purchase-tickets/`

**Prerequisites**: [plan.md](./plan.md), [spec.md](./spec.md), [research.md](./research.md), [data-model.md](./data-model.md), [contracts/api.md](./contracts/api.md), [quickstart.md](./quickstart.md)

**Tests**: **Included and required.** The spec's `done_when` demands `cargo test` cover every
valid transition, every invalid transition, reject-without-reason, requester denied admin
actions, and requester denied another user's ticket. Test tasks are therefore mandatory, not
optional.

**Organization**: Tasks are grouped by user story so each can be implemented, tested, and
delivered independently.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: `US1`…`US5`, matching the spec's user stories
- Every task names an exact file path

## Path Conventions

Single-crate web service in a new directory:

```text
familydesk-backend/
├── Cargo.toml  .env.example  .gitignore  README.md
├── migrations/     src/     tests/
```

All paths below are relative to the repository root
(`/Users/coldeye/projects/rust-tokio-axio/hello-axum`).

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Create the crate and its skeleton. Nothing here is feature-specific.

- [ ] T001 Create `familydesk-backend/Cargo.toml` — package `familydesk-backend`, `edition = "2024"`, with `[[bin]] name = "familydesk-backend"` and `[lib]`. Declare the approved dependency set from research.md R14 with exact minor pins: `axum = "0.8.9"`, `tokio = { version = "1.54", features = ["full"] }`, `sqlx = { version = "0.8", features = ["postgres","runtime-tokio","tls-rustls","chrono","uuid","migrate"] }`, `argon2 = "0.5"`, `jsonwebtoken = "9"`, `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`, `thiserror = "2"`, `uuid = { version = "1", features = ["v4","serde"] }`, `chrono = { version = "0.4", features = ["serde"] }`, `tower-http = { version = "0.6", features = ["trace"] }`, `tracing = "0.1"`, `tracing-subscriber = { version = "0.3", features = ["env-filter","json"] }`, `dotenvy = "0.15"`, `rand = "0.8"`. Add `[dev-dependencies]` `reqwest = { version = "0.12", features = ["json"] }` and `tokio-test = "0.4"` for integration tests. Commit the resolved `Cargo.lock`.
- [ ] T002 [P] Create `familydesk-backend/.env.example` with **placeholders only** (FR-019): `DATABASE_URL=postgres://familydesk:CHANGE_ME@vps.example.com:5432/familydesk`, `TEST_DATABASE_URL=postgres://familydesk:CHANGE_ME@vps.example.com:5432/familydesk_test`, `JWT_SECRET=replace-me-with-a-random-32-byte-secret`, `RUST_LOG=info`. No real credential may appear.
- [ ] T003 [P] Create `familydesk-backend/.gitignore` containing `.env`, `target/`, and `*.log` so no real secret is ever committed.
- [ ] T004 [P] Create the module tree with empty/stub modules: `familydesk-backend/src/lib.rs` (declares `pub mod config; pub mod state; pub mod error; pub mod auth; pub mod domain; pub mod db; pub mod api;` and exposes `pub fn app(state: AppState) -> axum::Router`) and `familydesk-backend/src/main.rs` (calls into the lib). Also stub `src/{config,state,error}.rs`, `src/auth/{mod,password,jwt,extractor}.rs`, `src/domain/{mod,role,status,ticket,transition}.rs`, `src/db/{mod,users,tickets}.rs`, `src/api/{mod,dto,auth,tickets}.rs`.
- [ ] T005 [P] Create `familydesk-backend/README.md` skeleton with the three headings required by `done_when`: Setup, Environment Variables, Endpoints. Body is filled in T042.
- [ ] T006 [P] Create `familydesk-backend/tests/common/mod.rs` — the shared test harness (research.md R3): read `TEST_DATABASE_URL`; if unset, print `"skipping: TEST_DATABASE_URL not set"` and return `None`. Otherwise create a unique throwaway schema per test binary, set `search_path` on a `PgPool`, apply `sqlx::migrate!` into it, and drop it on teardown. Expose `async fn app() -> Option<TestApp>` and helpers to log in as a seeded user and return a bearer token.

**Checkpoint**: `cargo build` succeeds with an empty router; no feature behaviour yet.

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Schema, error contract, auth primitives, and the transition table. Every user
story depends on this phase.

**⚠️ CRITICAL**: No user story work can begin until this phase is complete.

- [ ] T007 Create `familydesk-backend/migrations/0001_init.sql` — the three PostgreSQL enum types `user_role ('ADMIN','REQUESTER')`, `ticket_priority ('LOW','MEDIUM','HIGH')`, `ticket_status ('PENDING','APPROVED','REJECTED','CANCELLED','IN_PROGRESS','COMPLETED')` (data-model.md).
- [ ] T008 Extend `familydesk-backend/migrations/0001_init.sql` with the three tables and their constraints, quoting data-model.md verbatim: `users(id UUID PK default gen_random_uuid(), username TEXT NOT NULL UNIQUE CHECK (btrim(username) <> ''), password_hash TEXT NOT NULL CHECK (password_hash LIKE '$argon2%'), display_name TEXT NOT NULL CHECK (btrim(display_name) <> ''), role user_role NOT NULL, created_at/updated_at TIMESTAMPTZ NOT NULL default now())`; `tickets(id, item_name TEXT NOT NULL, price_idr BIGINT NOT NULL CHECK (price_idr > 0), priority ticket_priority NOT NULL, reason TEXT NOT NULL CHECK (btrim(reason) <> ''), rejection_reason TEXT NULL, requester_id UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT, status ticket_status NOT NULL default 'PENDING', created_at, updated_at)` with table checks `CHECK (btrim(item_name) <> '')`, `CHECK (status <> 'REJECTED' OR (rejection_reason IS NOT NULL AND btrim(rejection_reason) <> ''))`, `CHECK (status = 'REJECTED' OR rejection_reason IS NULL)`; `ticket_history(id, ticket_id UUID NOT NULL REFERENCES tickets(id) ON DELETE CASCADE, from_status ticket_status NULL, to_status ticket_status NOT NULL, actor_id UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT, note TEXT NULL, created_at TIMESTAMPTZ NOT NULL default now())` with `CHECK (from_status IS DISTINCT FROM to_status)`.
- [ ] T009 Extend `familydesk-backend/migrations/0001_init.sql` with the indexes `idx_users_username_lower ON users (lower(username))` UNIQUE, `idx_tickets_requester_created ON tickets (requester_id, created_at DESC, id DESC)`, `idx_tickets_status_created ON tickets (status, created_at DESC, id DESC)`, `idx_tickets_created ON tickets (created_at DESC, id DESC)`, `idx_history_ticket_created ON ticket_history (ticket_id, created_at ASC, id ASC)`; a `set_updated_at()` trigger on `users` and `tickets`; and the least-privilege grants from data-model.md (app role: no `DELETE` anywhere, no `UPDATE` on `ticket_history`).
- [ ] T010 [P] Create `familydesk-backend/migrations/0002_seed_users.sql` inserting `admin` (`ADMIN`), `alice` (`REQUESTER`), `bob` (`REQUESTER`) with pre-computed Argon2id PHC hashes (research.md R13). No plaintext password is stored.
- [ ] T011 [P] Implement `familydesk-backend/src/config.rs` — read `DATABASE_URL` and `JWT_SECRET` from the environment (via `dotenvy` in dev only), fail fast with a clear error when either is missing or `JWT_SECRET` is shorter than 32 bytes. Never log the values (FR-019).
- [ ] T012 [P] Implement `familydesk-backend/src/state.rs` — `AppState { pool: PgPool, jwt_secret: Arc<EncodingKey>, token_ttl: Duration }` deriving `Clone`.
- [ ] T013 [P] Implement `familydesk-backend/src/error.rs` — the `ApiError` enum and its `IntoResponse` impl producing exactly `{"error":{"code":"<CODE>","message":"<text>","details":[...]?}}` (FR-017). Closed code set: `VALIDATION_ERROR` 400, `UNAUTHENTICATED` 401, `INVALID_CREDENTIALS` 401, `FORBIDDEN` 403, `NOT_FOUND` 404, `INVALID_TRANSITION` 409, `INTERNAL_ERROR` 500. Log internal detail, never return it. `details` appears only for `VALIDATION_ERROR`.
- [ ] T014 [P] Implement `familydesk-backend/src/domain/role.rs` and `familydesk-backend/src/domain/status.rs` — `UserRole`, `TicketStatus`, `TicketPriority`, and `Action` enums with `sqlx::Type`, `Serialize`, `Deserialize`, and the `Display`/`FromStr` pairs used by query params and the database enums.
- [ ] T015 Implement `familydesk-backend/src/domain/transition.rs` — **the single authoritative transition table** (FR-010, FR-011). `pub fn next_status(current: TicketStatus, action: Action) -> Result<TicketStatus, TransitionError>` covering exactly: `Pending+Approve→Approved`, `Pending+Reject→Rejected`, `Pending+Cancel→Cancelled`, `Approved+StartPurchase→InProgress`, `InProgress+Complete→Completed`. Every other pair returns `TransitionError` naming the current status and the refused action. Include `pub fn is_terminal(TicketStatus) -> bool` for `COMPLETED`/`REJECTED`/`CANCELLED`. No other module may contain this mapping.
- [ ] T016 [P] Implement `familydesk-backend/src/auth/password.rs` — Argon2id (v0x13, 19 MiB, 2 iterations, 1 lane) `hash_password(&str) -> Result<String>` and `verify_password(hash, &str) -> Result<bool>`, using a 16-byte `rand` salt and PHC-string output (FR-018).
- [ ] T017 [P] Implement `familydesk-backend/src/auth/jwt.rs` — `issue_token(user_id, role, secret, ttl)` producing HS256 with `sub`, `role`, `iat`, `exp`; `decode_token(token, secret) -> Result<Claims>` mapping every failure to `ApiError::Unauthenticated`.
- [ ] T018 Implement `familydesk-backend/src/auth/extractor.rs` — `AuthUser { id: Uuid, role: UserRole }` as `FromRequestParts`, reading `Authorization: Bearer <jwt>`; and `AdminUser(AuthUser)` which returns `ApiError::Forbidden` for non-`ADMIN` callers (FR-003, FR-012). Depends on T013, T017.
- [ ] T019 [P] Implement `familydesk-backend/src/api/dto.rs` — request/response types with explicit validators (research.md R11) enforcing the data-model.md rules verbatim: `username` 3–50 chars; `password` min 8; `item_name` trimmed 1–200; `price_idr` integer `> 0`; `reason` trimmed 1–1000; `rejection_reason` trimmed 1–1000. Plus `PageQuery { page: 1, per_page: 20 }` clamped `1..=100` and the `Page<T> { data, meta: { page, per_page, total, total_pages } }` envelope. No password field may appear in any response type.
- [ ] T020 [P] Implement `familydesk-backend/src/db/users.rs` — `find_by_username` (case-insensitive on `lower(username)`) and `find_by_id`, selecting **explicit columns only** so `password_hash` is loaded solely by the login query.
- [ ] T021 Implement `familydesk-backend/src/db/tickets.rs` — `create_ticket` (insert ticket **and** its `from_status = NULL, to_status = 'PENDING'` history row in one transaction) and `get_ticket`/`list_tickets` with role-scoped filters and deterministic `ORDER BY created_at DESC, id DESC` pagination. Include `load_history(ticket_id)` returning entries oldest-first. Depends on T014, T019.
- [ ] T022 Implement `familydesk-backend/src/api/mod.rs` — assemble the `Router` under `/api/v1`, add `tower_http::trace::TraceLayer` and JSON `tracing_subscriber` init, and serve `GET /healthz` returning `{"status":"ok","database":"ok"}` (200) or `503` when `SELECT 1` fails. Depends on T011, T012, T013.
- [ ] T023 Write `familydesk-backend/tests/transitions.rs` — unit tests over `domain::transition::next_status` asserting **all 5 valid** transitions return the expected status and **all 25 remaining** `(status, action)` pairs return `Err` (the contracts/api.md matrix as oracle). Depends on T015.

**Checkpoint**: Foundation ready. Schema applies, auth primitives compile, the transition table is proven correct.

---

## Phase 3: User Story 1 — Requester submits and tracks a request (Priority: P1) 🎯 MVP

**Goal**: A requester signs in, creates a ticket, and reads back only their own tickets with
full detail and history.

**Independent Test**: Sign in as `bob`, create a ticket, list tickets, open the detail.
Sign in as `alice` and confirm `bob`'s ticket is invisible and returns `404` on direct access.

### Tests for User Story 1 ⚠️

> Write these first and confirm they **fail** before implementing.

- [ ] T024 [P] [US1] Write `familydesk-backend/tests/api_auth.rs` — login succeeds with valid credentials (`200`, token and user present, **no** password field in the body); wrong password returns `401 INVALID_CREDENTIALS`; unknown username returns the **same** `401`; a protected endpoint without a token returns `401 UNAUTHENTICATED`; a malformed token returns `401`.
- [ ] T025 [P] [US1] Write `familydesk-backend/tests/authz.rs` — `alice` requesting `bob`'s ticket by id gets `404 NOT_FOUND` (never `403`), and `alice`'s list does not contain `bob`'s tickets; `bob`'s list contains only his own; an `ADMIN` list contains every ticket.
- [ ] T026 [P] [US1] Write `familydesk-backend/tests/validation.rs` — creating a ticket with `price_idr` of `0` and of `-1` returns `400 VALIDATION_ERROR`; empty and 201-char `item_name` return `400`; empty `reason` returns `400`; an unknown `priority` returns `400`. Each refusal leaves no ticket row behind.

### Implementation for User Story 1

- [ ] T027 [US1] Implement `POST /api/v1/auth/login` in `familydesk-backend/src/api/auth.rs` — validate the body, look the user up, verify with Argon2id, issue a token, return `{token, expires_at, user}`. Both unknown-user and wrong-password paths return the identical `401 INVALID_CREDENTIALS` (no user enumeration). Depends on T016, T017, T020.
- [ ] T028 [US1] Implement `POST /api/v1/tickets` in `familydesk-backend/src/api/tickets.rs` — authenticated (`AuthUser`), validate via `dto::CreateTicketRequest`, call `db::tickets::create_ticket`, return `201` with `TicketDetail` whose history holds exactly one `null → PENDING` entry (FR-004, FR-005). Depends on T019, T021.
- [ ] T029 [US1] Implement `GET /api/v1/tickets` in `familydesk-backend/src/api/tickets.rs` — scope by role: `REQUESTER` filters `requester_id = caller`, `ADMIN` filters nothing; accept optional `status`, `page`, `per_page`; return the `Page<TicketSummary>` envelope; an owner with no tickets gets `200` and an empty `data` array (FR-006, FR-007). Depends on T021.
- [ ] T030 [US1] Implement `GET /api/v1/tickets/{id}` in `familydesk-backend/src/api/tickets.rs` — return `TicketDetail` (including `history` oldest-first) to the owner or any Admin; return `404 NOT_FOUND` for a requester who is not the owner; `400` when `{id}` is not a UUID (FR-008, FR-009). Depends on T021.
- [ ] T031 [US1] Register the US1 routes in `familydesk-backend/src/api/mod.rs` — `/api/v1/auth/login` (public) and `/api/v1/tickets`, `/api/v1/tickets/{id}` (authenticated). Confirm Axum 0.8 `{id}` path syntax.

**Checkpoint**: US1 fully functional and testable on its own — this is the MVP.

---

## Phase 4: User Story 2 — Admin reviews and decides (Priority: P2)

**Goal**: The Admin sees the pending queue and approves or rejects, with a reason required on
rejection.

**Independent Test**: With a pending ticket, `GET /api/v1/tickets/pending` as `admin` lists it;
approve returns `200` with `status: "APPROVED"`; reject without a reason returns `400`; reject with a
reason returns `200` with `status: "REJECTED"` and the reason is visible to the owner; a `REQUESTER`
calling any of these gets `403`.

### Tests for User Story 2 ⚠️

- [ ] T032 [P] [US2] Extend `familydesk-backend/tests/transitions.rs` — `PENDING`+approve → `200 APPROVED` with a new history entry; `APPROVED`/`IN_PROGRESS`/`COMPLETED`/`REJECTED`/`CANCELLED` + approve → `409 INVALID_TRANSITION` with status **and** history length unchanged; the same sweep for reject.
- [ ] T033 [P] [US2] Extend `familydesk-backend/tests/validation.rs` — reject with `{}`, `{"reason":""}`, and `{"reason":"   "}` each return `400 VALIDATION_ERROR` and leave the ticket `PENDING`; reject with a real reason returns `200`, sets `rejection_reason`, and the owner can read it on detail.
- [ ] T034 [P] [US2] Extend `familydesk-backend/tests/authz.rs` — `REQUESTER` calling approve, reject, and the pending queue all return `403 FORBIDDEN` and change nothing; `ADMIN` succeeds.

### Implementation for User Story 2

- [ ] T035 [US2] Implement `familydesk-backend/src/db/tickets.rs::apply_transition` — the shared compare-and-swap writer (research.md R6): resolve the target via `domain::transition::next_status`, run `UPDATE tickets SET status = $new, updated_at = now() WHERE id = $id AND status = $expected`, and inside the **same transaction** insert the `ticket_history` row (`from_status`, `to_status`, `actor_id`, `note`). Zero affected rows → roll back and return `ApiError::InvalidTransition`. Depends on T015, T021.
- [ ] T036 [US2] Implement `POST /api/v1/tickets/{id}/approve` in `familydesk-backend/src/api/tickets.rs` — `AdminUser` only; `PENDING → APPROVED`; return `200 TicketDetail` (FR-010, FR-012). Depends on T035.
- [ ] T037 [US2] Implement `POST /api/v1/tickets/{id}/reject` in `familydesk-backend/src/api/tickets.rs` — `AdminUser` only; require a trimmed non-empty `reason`, store it as `rejection_reason` and as the history `note`; `PENDING → REJECTED` (FR-013, FR-015). Depends on T035.
- [ ] T038 [US2] Implement `GET /api/v1/tickets/pending` in `familydesk-backend/src/api/tickets.rs` — `AdminUser` only; always filtered to `status = PENDING`, paginated, newest first (FR-007). Depends on T021.
- [ ] T039 [US2] Register the US2 routes in `familydesk-backend/src/api/mod.rs`. Verify Axum matches the static `/tickets/pending` before the `/tickets/{id}` parameter route.

**Checkpoint**: US1 and US2 both work independently.

---

## Phase 5: User Story 3 — Admin purchases and completes (Priority: P3)

**Goal**: The Admin moves an approved ticket to in-progress, then to completed.

**Independent Test**: With an approved ticket, `start-purchase` returns `200 IN_PROGRESS`, then
`complete` returns `200 COMPLETED`, and the owner's detail shows both changes in order. Calling
either on a `PENDING` ticket returns `409`.

### Tests for User Story 3 ⚠️

- [ ] T040 [P] [US3] Extend `familydesk-backend/tests/transitions.rs` — `APPROVED`+start-purchase → `200 IN_PROGRESS`; `IN_PROGRESS`+complete → `200 COMPLETED`; `PENDING`/`COMPLETED`/`REJECTED`/`CANCELLED` + either action → `409` with state and history unchanged; the full `PENDING → APPROVED → IN_PROGRESS → COMPLETED` walk yields exactly 4 ordered history entries.
- [ ] T041 [P] [US3] Extend `familydesk-backend/tests/authz.rs` — `REQUESTER` calling start-purchase and complete returns `403` and changes nothing.

### Implementation for User Story 3

- [ ] T042 [US3] Implement `POST /api/v1/tickets/{id}/start-purchase` in `familydesk-backend/src/api/tickets.rs` — `AdminUser` only; `APPROVED → IN_PROGRESS` via `apply_transition` (FR-010, FR-013). Depends on T035.
- [ ] T043 [US3] Implement `POST /api/v1/tickets/{id}/complete` in `familydesk-backend/src/api/tickets.rs` — `AdminUser` only; `IN_PROGRESS → COMPLETED` via `apply_transition` (FR-010, FR-013). Depends on T035.
- [ ] T044 [US3] Register the US3 routes in `familydesk-backend/src/api/mod.rs`.

**Checkpoint**: US1, US2, and US3 all work independently; the main lifecycle is complete.

---

## Phase 6: User Story 4 — Requester cancels their own pending request (Priority: P4)

**Goal**: A requester withdraws a ticket they own while it is still pending.

**Independent Test**: `bob` cancels his own pending ticket → `200 CANCELLED`; `alice` cancelling
it → `404`; `bob` cancelling an approved ticket → `409`.

### Tests for User Story 4 ⚠️

- [ ] T045 [P] [US4] Extend `familydesk-backend/tests/transitions.rs` — `PENDING`+cancel by the owner → `200 CANCELLED` with a history entry; `APPROVED`/`IN_PROGRESS`/`COMPLETED`/`REJECTED`/`CANCELLED` + cancel → `409` unchanged; a second cancel of a `CANCELLED` ticket → `409`.
- [ ] T046 [P] [US4] Extend `familydesk-backend/tests/authz.rs` — `alice` cancelling `bob`'s ticket returns `404` (not `403`) and changes nothing; an `ADMIN` cancelling someone else's ticket is refused because cancel is requester-owned (FR-014).

### Implementation for User Story 4

- [ ] T047 [US4] Implement `POST /api/v1/tickets/{id}/cancel` in `familydesk-backend/src/api/tickets.rs` — authenticated; load the ticket, require `requester_id == caller` (else `404`), then `PENDING → CANCELLED` via `apply_transition`, recording the caller as actor (FR-014). Depends on T035.
- [ ] T048 [US4] Register the US4 route in `familydesk-backend/src/api/mod.rs`.

**Checkpoint**: All four action flows work independently.

---

## Phase 7: User Story 5 — Every status change is auditable (Priority: P5)

**Goal**: The history reads as a complete, ordered account of what happened, who did it, and
when.

**Independent Test**: Drive a ticket through approve → purchase → complete, then open the detail
and confirm four entries in chronological order with the correct actor on each.

### Tests for User Story 5 ⚠️

- [ ] T049 [P] [US5] Write `familydesk-backend/tests/history.rs` — creation yields exactly one `null → PENDING` entry; a full approve/start/complete walk yields 4 entries in ascending `created_at` with the acting user on each; a `REJECTED` ticket's history `note` holds the rejection reason; refused transitions add nothing; concurrent approve calls on one pending ticket produce exactly one `200` and one `409` with exactly one new history row (research.md R6).

### Implementation for User Story 5

- [ ] T050 [US5] Implement `familydesk-backend/src/db/tickets.rs::load_history` refinement — return entries ordered by `created_at ASC, id ASC` with the actor's `display_name` joined in, and confirm `GET /api/v1/tickets/{id}` serialises the documented `TicketDetail.history` shape (FR-016). Depends on T021, T030.

**Checkpoint**: Audit trail is complete and proven.

---

## Phase 8: Polish & Cross-Cutting Concerns

**Purpose**: Documentation, lint gates, and end-to-end validation.

- [ ] T051 [P] Complete `familydesk-backend/README.md` — setup steps, environment variables, and **every** endpoint with a sample request and response, exactly as in contracts/api.md (spec `done_when`).
- [ ] T052 [P] Run `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` in `familydesk-backend/`; fix every finding. Both must exit `0`.
- [ ] T053 Run `cargo build` and `cargo test` and confirm all three gates (`build`, `clippy -D warnings`, `test`) exit `0`. Record the real output for the final report.
- [ ] T054 [P] Execute the validation scenarios in [quickstart.md](./quickstart.md) V1–V8 against the VPS database and confirm each expected outcome.
- [ ] T055 [P] Security review pass — confirm no `DELETE` grant exists in migrations, no password appears in any DTO or log line, `.env` is git-ignored, and every handler carries an `AuthUser` or `AdminUser` extractor (G2, G5, G6).
- [ ] T056 Verify `sqlx migrate run` succeeds from an empty database on the VPS and that re-running is a no-op (spec `done_when`).

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: No dependencies — start immediately.
- **Foundational (Phase 2)**: Depends on Setup — **BLOCKS all user stories**.
- **User Stories (Phases 3–7)**: All depend on Foundational.
  - US2, US3, US4, US5 all depend on T035 (`apply_transition`), which lives in US2. In
    practice implement US2 before US3–US5, or move T035 into Phase 2 if you want them
    fully parallel.
- **Polish (Phase 8)**: Depends on all desired user stories.

### User Story Dependencies

| Story | Depends on | Notes |
| --- | --- | --- |
| US1 (P1) | Foundational | No cross-story dependency — **the MVP** |
| US2 (P2) | Foundational | Introduces `apply_transition` (T035) |
| US3 (P3) | US2 (T035) | Reuses the CAS writer |
| US4 (P4) | US2 (T035) | Reuses the CAS writer |
| US5 (P5) | US1, US2 | Observes history written by both |

### Within Each User Story

1. Tests first — confirm they **fail**.
2. DB layer before handlers.
3. Handlers before route registration.
4. Story complete before moving to the next priority.

### Parallel Opportunities

- **Phase 1**: T002–T006 run together after T001.
- **Phase 2**: T010, T011, T012, T013, T014, T016, T017, T019, T020 have no cross-dependencies.
- **Per story**: all `[P]` test tasks can be written together.
- **Across stories**: US3, US4, US5 are small and can be picked up in parallel once US2 lands.

---

## Parallel Example: User Story 1

```bash
# Write all three US1 test files together:
Task: "tests/api_auth.rs — login success, wrong password, unknown user, missing token"
Task: "tests/authz.rs — cross-user 404, role-scoped lists"
Task: "tests/validation.rs — price_idr, item_name, reason, priority"

# Then the two independent DB readers:
Task: "src/db/users.rs — find_by_username, find_by_id"
Task: "src/api/dto.rs — validators + Page envelope"
```

## Parallel Example: Phase 2

```bash
Task: "src/domain/transition.rs — the transition table"     # T015
Task: "src/auth/password.rs — Argon2id hash/verify"          # T016
Task: "src/auth/jwt.rs — issue/decode"                       # T017
Task: "src/error.rs — ApiError + code set"                   # T013
Task: "migrations/0002_seed_users.sql — seeded accounts"     # T010
```

---

## Implementation Strategy

### MVP First (User Story 1 Only)

1. Phase 1 — Setup.
2. Phase 2 — Foundational (**critical**, blocks everything).
3. Phase 3 — US1.
4. **STOP and VALIDATE** with quickstart V1–V3 and V8.
5. Ship/demo.

### Incremental Delivery

1. Setup + Foundational → foundation ready.
2. US1 → validate → the requester can submit and track (MVP).
3. US2 → validate → the Admin can decide.
4. US3 → validate → the loop closes.
5. US4 → validate → withdrawal works.
6. US5 → validate → the audit trail is trustworthy.
7. Polish → README, lint gates, quickstart run.

### Definition of Done (from spec.md)

- `cargo build` — no errors.
- `cargo clippy -- -D warnings` — passes.
- `cargo test` — passes, covering every transition, every invalid transition, reject without reason, requester denied admin actions, requester denied another user's ticket.
- `sqlx migrate run` — succeeds from empty on the VPS.
- `README.md` — setup, env vars, every endpoint with samples.

---

## Notes

- `[P]` means different files with no dependency on an incomplete task.
- `[US#]` maps a task to its user story for traceability.
- Every task names an exact file path — no task should require guessing.
- Commit after each task or logical group.
- Tests are mandatory here: the spec's `done_when` names them explicitly.
- **Blocked-by-user**: `plan.md` G1 (no ratified constitution) is still open. It does not block implementation, only future governance checks.
