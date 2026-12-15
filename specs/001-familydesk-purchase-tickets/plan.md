# Implementation Plan: FamilyDesk Purchase Request Ticketing

**Branch**: `001-familydesk-purchase-tickets` | **Date**: 2026-12-15 | **Spec**: [spec.md](./spec.md)

**Input**: Feature specification from `/specs/001-familydesk-purchase-tickets/spec.md`

## Summary

Build the FamilyDesk backend MVP: a Rust web service that lets family members submit
purchase requests and lets the father (Admin) review, approve, reject, purchase, and
complete them. Requesters track only their own tickets; Admins see all.

Technical approach: an Axum 0.8 router on Tokio, SQLx 0.8 against PostgreSQL 17, Argon2id
password hashing, and HS256 JWT bearer auth. The ticket lifecycle is enforced by one pure
function in `domain/transition.rs` backed by a compare-and-swap `UPDATE`, and every applied
change writes a `ticket_history` row inside the same transaction. Ten REST endpoints under
`/api/v1` cover the whole feature; no frontend is built.

## Technical Context

**Language/Version**: Rust 1.100.1 (edition 2024)

**Primary Dependencies**: Axum 0.8.9, Tokio 1.54 (`full`), SQLx 0.8 (`postgres`,
`runtime-tokio`, `tls-rustls`, `chrono`, `uuid`, `migrate`), Argon2 0.5, jsonwebtoken 9,
serde 1 / serde_json 1, thiserror 2, uuid 1 (`v4`, `serde`), chrono 0.4 (`serde`),
tower-http 0.6 (`trace`), tracing 0.1 / tracing-subscriber 0.3, dotenvy 0.15, rand 0.8.
**Dependency approval**: ✅ **approved by the user on 2026-12-15** — all twelve crates in
[research.md R14](./research.md#r14-dependency-approval-approved-2026-12-15).

**Storage**: PostgreSQL 17. Three tables (`users`, `tickets`, `ticket_history`), three enum
types, SQL migrations under `migrations/`.

**Testing**: `cargo test` (built-in). Integration tests boot the Axum app in-process against
the VPS PostgreSQL, each binary owning a throwaway schema; unit tests cover the transition
table and validators.

**Target Platform**: Linux/macOS server process, single binary.

**Project Type**: web-service (REST API, no client).

**Performance Goals**: ticket list and detail p95 under 100 ms at 1,000 tickets; login under
200 ms (Argon2id dominates); no endpoint issues more than 4 queries.

**Constraints**: `cargo build`, `cargo clippy -- -D warnings`, and `cargo test` must all exit
`0`. No hardcoded credentials; `DATABASE_URL` from environment. PostgreSQL runs on the
user's VPS (reachable over the network, **no Docker**). `sqlx-cli` is not installed and must
be added once for migrations. Rust 1.100.1 is already on the dev machine.

**Scale/Scope**: one family, ≤ 10 users, ≤ 10k tickets lifetime. Ten endpoints, three tables,
four test files.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

### Result: **PASS with one recorded gap**

`.specify/memory/constitution.md` is **still the unresolved scaffold**. It contains only
placeholder tokens (`[PROJECT_NAME]`, `[PRINCIPLE_1_NAME]` … `[GOVERNANCE_RULES]`) and no
ratified principles, version, or dates. `/speckit.constitution` was run against this repo but
the supplied input was a feature request with no governance content, so nothing was ratified.

| Gate | Source | Status |
| --- | --- | --- |
| G1 — No placeholder principles to satisfy | constitution.md (empty) | ⚠️ **No gates defined** — cannot check |
| G2 — Role-based authorization on every endpoint | spec FR-003, FR-009, FR-012–FR-014 | ✅ Planned: extractor + `AdminUser` newtype |
| G3 — One authoritative transition implementation | spec FR-010, FR-011 | ✅ Planned: `domain/transition.rs` only |
| G4 — Refusals change nothing | spec FR-011, SC-002 | ✅ Planned: guarded `UPDATE` + transaction rollback |
| G5 — No hardcoded credentials, no committed real `.env` | spec FR-019 | ✅ Planned: `DATABASE_URL`/`JWT_SECRET` from env, `.env.example` placeholders only, `.env` git-ignored |
| G6 — Passwords hashed, never plaintext | spec FR-018 | ✅ Planned: Argon2id, PHC strings, no password in any response |
| G7 — Non-empty reason on rejection | spec FR-015 | ✅ Planned: DTO validation + DB `CHECK` |
| G8 — Standard error format | spec FR-017 | ✅ Planned: single `ApiError` → `{error:{code,message,details?}}` |
| G9 — No unapproved dependencies | spec constraints | ✅ **PASS — all 12 crates approved 2026-12-15** (R14) |
| G10 — MVP scope only | spec scope | ✅ Planned: no notifications, comments, budgets, Redis, frontend |

### Gate detail

**G1** is a genuine gap, not a pass. No project principles exist, so this plan can only be
checked against the spec's own constraints (G2–G10). Ratifying a constitution is separate
work and is **not** done here.

**G9** is now closed. The request states: *"Ask before adding any dependency not listed in
this prompt."* The prompt names Axum, Tokio, PostgreSQL, SQLx; the twelve additional crates
were listed for sign-off in [research.md R14](./research.md#r14-dependency-approval-approved-2026-12-15)
and **the user approved all of them on 2026-12-15**. Implementation is unblocked.

**No violations require a Complexity Tracking entry** — the design adds no project, layer, or
pattern beyond what the request and spec demand.

## Project Structure

### Documentation (this feature)

```text
specs/001-familydesk-purchase-tickets/
├── plan.md              # This file
├── spec.md              # Feature specification
├── research.md          # Phase 0 — 15 decisions with alternatives
├── data-model.md        # Phase 1 — entities, constraints, state machine
├── quickstart.md        # Phase 1 — 8 runnable validation scenarios
├── contracts/
│   └── api.md           # Phase 1 — HTTP contract, 11 endpoints + transition matrix
└── checklists/
    └── requirements.md  # Spec quality checklist
```

`tasks.md` is produced later by `/speckit.tasks`, not here.

### Source Code (repository root)

Single crate at the **repository root** — no subdirectory. The existing `hello-axum` demo
(`src/main.rs` with a `Hello, world!` route) is replaced by the FamilyDesk entry point; the
package name stays `hello-axum` and `Cargo.toml` gains the approved dependencies.

```text
hello-axum/
├── Cargo.toml                   # Existing crate + approved dependencies
├── Cargo.lock                   # Committed
├── .env.example                 # Placeholders only
├── .gitignore                   # Includes .env
├── README.md                    # Setup, env vars, every endpoint with samples
├── migrations/
│   ├── 0001_init.sql            # Enums, tables, indexes, triggers, grants
│   └── 0002_seed_users.sql      # admin, alice, bob (Argon2id hashes)
├── src/
│   ├── main.rs                  # Binary: config, pool, router, serve
│   ├── lib.rs                   # Crate root: `app()` for tests
│   ├── config.rs                # Env loading + validation (fails fast)
│   ├── state.rs                 # AppState { pool, jwt_secret, ttl }
│   ├── error.rs                 # ApiError -> IntoResponse, closed code set
│   ├── auth/
│   │   ├── mod.rs
│   │   ├── password.rs          # Argon2id hash / verify
│   │   ├── jwt.rs               # Issue / decode
│   │   └── extractor.rs         # AuthUser, AdminUser (FromRequestParts)
│   ├── domain/
│   │   ├── mod.rs
│   │   ├── role.rs              # UserRole
│   │   ├── status.rs            # TicketStatus, Priority, Action
│   │   ├── ticket.rs            # Ticket, TicketDetail, HistoryEntry
│   │   └── transition.rs       # THE single transition table (FR-010)
│   ├── db/
│   │   ├── mod.rs
│   │   ├── users.rs             # find_by_username, find_by_id
│   │   └── tickets.rs           # create, list, get, apply_transition, history
│   └── api/
│       ├── mod.rs               # Router assembly + /healthz
│       ├── dto.rs               # Request/response types + validation
│       ├── auth.rs              # POST /auth/login
│       └── tickets.rs           # ticket handlers
└── tests/
    ├── common/mod.rs            # `TEST_DATABASE_URL` guard, app boot, seeding
    ├── transitions.rs           # Valid + invalid matrix, history atomicity
    ├── validation.rs            # Reject without reason, price, name, priority
    ├── authz.rs                 # Requester denied admin actions; cross-user reads
    └── api_auth.rs              # Login success/failure, unauthenticated access
```

**Structure Decision**: Single-crate web service at the repository root, split by
responsibility (`api` → `domain` → `db`) so the transition rule and the authorization
newtypes are isolated from HTTP and SQL. No workspace, no subdirectory: the user overrode the
original "new `familydesk-backend/` directory" scope constraint, so the code lives directly in
`/src`. The crate keeps the name `hello-axum` because renaming it was not requested.

## Phase 0: Research

Complete. Fifteen decisions recorded in [research.md](./research.md), each with rationale and
rejected alternatives. All Technical Context unknowns are resolved, and the dependency gate
(R14) is approved.

## Phase 1: Design

Complete.

- **[data-model.md](./data-model.md)** — three tables with column types, `CHECK` constraints,
  indexes, grants, the transition table, and validation rules.
- **[contracts/api.md](./contracts/api.md)** — 11 endpoints with request/response samples,
  the closed error-code set, pagination envelope, and the full transition matrix.
- **[quickstart.md](./quickstart.md)** — prerequisites, VPS PostgreSQL connection, migration,
  build and test commands, and 8 runnable validation scenarios.

## Post-Design Constitution Re-check

| Gate | After design | Note |
| --- | --- | --- |
| G1 | ⚠️ Unchanged — no constitution | Not fixable inside this plan |
| G2 | ✅ | `AuthUser`/`AdminUser` extractors; each contract row states its role |
| G3 | ✅ | `domain/transition.rs` is the only place the table exists |
| G4 | ✅ | Guarded `UPDATE ... WHERE status = $expected`; 0 rows → 409, rollback |
| G5 | ✅ | `.env.example` placeholders; `.env` ignored; env-only config |
| G6 | ✅ | Argon2id PHC; `password_hash LIKE '$argon2%'` check; no password field in DTOs |
| G7 | ✅ | Three layers: serde, validator, DB `CHECK` |
| G8 | ✅ | `ApiError` + closed code set, documented per endpoint |
| G9 | ✅ **Closed** | All 12 crates approved 2026-12-15 |
| G10 | ✅ | Ten endpoints, three tables; out-of-scope items untouched |

**Verdict**: ✅ Design passes every gate the spec defines. G1 remains a process gap (no
ratified constitution), not a design flaw. **Implementation is unblocked.**

## Complexity Tracking

No violations to justify. The design uses one crate, three tables, and no abstraction beyond
what the requirements demand.

## Risks & Open Items

| # | Item | Impact | Mitigation |
| --- | --- | --- | --- |
| 1 | ~~Dependency approval pending~~ | ✅ Resolved 2026-12-15 | R14 approved in full |
| 2 | No ratified constitution (G1) | Plan checked against spec only | Ratify separately via `/speckit.constitution` |
| 3 | `sqlx-cli` not installed | `sqlx migrate run` unavailable until then | `cargo install sqlx-cli --no-default-features --features postgres,rustls` (quickstart §2) |
| 4 | VPS PostgreSQL must be reachable from the dev machine | Setup can fail outside the codebase | Allow the dev IP in `pg_hba.conf`; verify with `psql "$DATABASE_URL" -c 'select 1'` |
| 5 | Argon2 makes login CPU-bound | Slow login under load | 19 MiB / 2 iterations; documented target 200 ms |
| 6 | Concurrent decisions on one ticket | Double-approve | CAS `UPDATE` guard; covered by `tests/transitions.rs` |
