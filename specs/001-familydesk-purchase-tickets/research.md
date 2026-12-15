# Phase 0 Research: FamilyDesk Purchase Request Ticketing

**Feature**: `001-familydesk-purchase-tickets`
**Date**: 2026-12-15

All Technical Context unknowns are resolved below. Each entry records the decision, why it
was chosen, and what was rejected.

---

## R1. Runtime and web framework

- **Decision**: Tokio 1.54 (multi-threaded runtime, `features = ["full"]`) with Axum 0.8.9.
- **Rationale**: Both are named as mandatory in the request. Axum 0.8 is already the
  version pinned in the parent `hello-axum` crate, so the toolchain is proven on this machine.
  Axum 0.8 uses `{id}` path syntax and `async` trait extractors, which fit the custom
  authentication extractor in R5.
- **Alternatives considered**: Actix-Web (rejected — not requested), poem and warp (rejected —
  not requested). Hyper directly rejected: Axum already provides the routing and extractor
  layer and is requested.

## R2. Database access layer

- **Decision**: SQLx 0.8 with `postgres`, `runtime-tokio`, `tls-rustls`, `chrono`, `uuid`,
  `migrate` features. **Runtime queries** (`sqlx::query_as` + `FromRow`), not the
  compile-time `query!` macros.
- **Rationale**: SQLx is mandatory. Runtime queries avoid requiring a live database and
  `sqlx prepare` metadata at `cargo build` time, which matters because `cargo build` and
  `cargo clippy` must pass on a machine with no PostgreSQL (confirmed: no local `psql`,
  no `sqlx-cli`). Compile-time macros would make the build depend on a reachable database.
- **Alternatives considered**: `sqlx::query!` macros (rejected for the build-portability
  reason above; can be adopted later once a migration workflow is established), Diesel and
  SeaORM (rejected — SQLx is requested), raw `tokio-postgres` (rejected — loses migrations
  and pooling).

## R3. Runtime for integration tests

- **Decision**: PostgreSQL 17 on the user's VPS, reached over the network. Integration
  tests read `TEST_DATABASE_URL`, create a uniquely-named schema per test binary, apply
  migrations with `sqlx::migrate!` into that schema, and drop it on teardown.
- **Rationale**: The user runs PostgreSQL on a VPS and does not use Docker, so no container
  harness is possible. Per-binary schemas give isolation without needing `CREATEDB` rights
  on the VPS; `search_path` is set on the pool so unqualified SQL stays portable. Tests skip
  with a printed reason when `TEST_DATABASE_URL` is unset, so `cargo test` stays green
  offline.
- **Alternatives considered**: Docker/testcontainers (rejected — the user does not use Docker
  for this project), a dedicated test *database* per run (rejected — needs `CREATEDB` on the
  VPS; schemas need only `CREATE`), `sqlx::test` attribute (rejected — provisions databases
  through `DATABASE_URL` and would hit the same privilege requirement), SQLite (rejected —
  the request mandates PostgreSQL, and enum plus `CHECK` semantics differ).

## R4. Password hashing

- **Decision**: `argon2` crate (0.5) with `Argon2id`, version `0x13`, 19 MiB memory, 2
  iterations, 1 lane, 16-byte random salt per hash, PHC-string storage.
- **Rationale**: The request names Argon2 explicitly. These are the OWASP-recommended
  Argon2id parameters and they verify in well under 100 ms per login on this machine.
- **Alternatives considered**: bcrypt (rejected — not requested, and 72-byte truncation is a
  needless footgun), scrypt (rejected — not requested), SHA-256 with salt (rejected —
  rejected by the request, which demands a password-hashing algorithm).

## R5. Authentication and authorization

- **Decision**: Stateless JWT bearer tokens (`jsonwebtoken` 9, HS256, `sub` = user UUID,
  `role` claim, 24 h expiry, secret from `JWT_SECRET`). Authorization is enforced by a
  `FromRequestParts` extractor producing `AuthUser { id, role }` plus an
  `AdminUser` newtype that rejects non-admins with `403`.
- **Rationale**: The spec defers sign-in mechanism to an assumption; JWT is the standard
  choice for a stateless service and needs no session store. The two-extractor split makes
  "Admin-only" a type-level property, so an endpoint that forgets the check fails to compile
  rather than silently leaking access.
- **Alternatives considered**: Cookie sessions with a store (rejected — needs Redis or a
  session table, and Redis is explicitly out of scope), API keys (rejected — no per-user
  identity or role), OAuth2 (rejected — no identity provider in a single-family deployment).
- **Ownership rule**: a requester may read or cancel only tickets whose `requester_id`
  matches their `sub`. A non-owner gets `404`, not `403`, so ticket existence is not leaked
  (spec edge case, FR-009).

## R6. Status transition enforcement (single authoritative place)

- **Decision**: One pure function, `domain::transition::next_status(current, action) ->
  Result<TicketStatus, TransitionError>`, holds the whole transition table. Persistence
  applies it with a **guarded UPDATE**: `UPDATE tickets SET status = $new WHERE id = $id AND
  status = $expected`. Zero affected rows means a concurrent change or an illegal
  transition, and the transaction rolls back with `409 INVALID_TRANSITION`.
- **Rationale**: FR-010 and FR-011 require exactly one authoritative place and require
  refusals to change nothing. The guarded `WHERE status = $expected` gives compare-and-swap
  semantics, so two simultaneous decisions on one pending ticket cannot both win — the
  second sees zero rows and is refused. A read-then-write without the guard would race.
- **Alternatives considered**: A PostgreSQL trigger (rejected — hides the rule from Rust
  code and from unit tests; also duplicates the table), a `status` state machine column
  (rejected — redundant), validating in each handler (rejected — directly violates FR-010).

## R7. Ticket history recording

- **Decision**: An `INSERT INTO ticket_history` happens in the **same transaction** as the
  `UPDATE tickets`. Creation inserts an entry with `from_status = NULL` and
  `to_status = 'PENDING'`. A refused transition inserts nothing because the transaction
  rolls back.
- **Rationale**: FR-016 and SC-005 need actor and time on every change, and the edge case
  "a refused change leaves the history unchanged" falls out of transactionality for free.
- **Alternatives considered**: Application-level logging (rejected — not queryable, lost on
  crash), a separate audit stream (rejected — out of scope), `pg_audit` (rejected — an
  operational extension, not an MVP concern).

## R8. Rejection reason requirement

- **Decision**: Enforced in three layers: `serde` requires the field; a validator rejects
  empty or whitespace-only strings with `400 VALIDATION_ERROR`; and a database
  `CHECK (status <> 'REJECTED' OR (rejection_reason IS NOT NULL AND btrim(rejection_reason)
  <> ''))` makes the invariant unbreakable.
- **Rationale**: FR-015 says a rejection without a reason must be refused. Application
  checks alone can be bypassed by a future code path; the `CHECK` closes that.
- **Alternatives considered**: Application check only (rejected — a second write path could
  skip it), `NOT NULL` alone (rejected — an empty string satisfies `NOT NULL`).

## R9. Error response format

- **Decision**: One `ApiError` enum implementing `IntoResponse`, serialising to
  `{"error": {"code": "<STABLE_CODE>", "message": "<human text>", "details": [...]?}}`.
  Codes are a closed set: `VALIDATION_ERROR` (400), `UNAUTHENTICATED` (401),
  `INVALID_CREDENTIALS` (401), `FORBIDDEN` (403), `NOT_FOUND` (404), `INVALID_TRANSITION`
  (409), `INTERNAL_ERROR` (500). Internal detail is logged, never returned.
- **Rationale**: FR-017 requires one consistent shape with a stable machine code and a
  human message. A closed code set lets clients branch without parsing prose.
- **Alternatives considered**: RFC 9457 `application/problem+json` (nearly identical
  shape; rejected only to keep the client contract minimal and the dependency list short),
  bare string bodies (rejected — not machine-readable).

## R10. Pagination and ordering

- **Decision**: Cursor-free offset pagination on list endpoints: `?page=1&per_page=20`
  (`per_page` clamped to 1..=100), `ORDER BY created_at DESC, id DESC`, response carries
  `meta { page, per_page, total, total_pages }`.
- **Rationale**: The spec assumes bounded pages. Offset paging is the simplest option for a
  single-family dataset and is trivially testable. The `id` tiebreaker makes ordering
  deterministic when timestamps collide.
- **Alternatives considered**: Keyset pagination (rejected — overkill at this scale), no
  pagination (rejected — violates the stated assumption), `Link` headers only (rejected —
  harder to consume than a body envelope).

## R11. Validation and input types

- **Decision**: Validate in explicit `TryFrom`/`validate()` implementations on request DTOs
  rather than the `validator` crate. `price_idr` is `i64` and must be `> 0`;
  `item_name` 1..=200 chars after trimming; `reason` 1..=1000; `priority` is the enum.
- **Rationale**: The request says to ask before adding dependencies, and the rules fit in a
  few dozen lines. A `CHECK` constraint backs the price rule at the storage layer.
- **Alternatives considered**: `validator` crate (rejected — unapproved dependency for
  trivial logic; revisit if validation grows), `garde` (rejected — same reason).

## R12. Observability

- **Decision**: `tracing` + `tracing-subscriber` with `EnvFilter` (default `info`), a
  per-request span via `tower_http::trace::TraceLayer`, JSON logs, and a `GET /healthz`
  endpoint that pings the pool.
- **Rationale**: Needed to diagnose refusals and 500s in a service whose whole value is a
  trustworthy audit trail.
- **Alternatives considered**: `println!` (rejected — unstructured), OpenTelemetry exporter
  (rejected — out of scope for the MVP).

## R13. Seeded accounts

- **Decision**: A second migration, `0002_seed_users.sql`, inserts one `ADMIN` and two
  `REQUESTER` accounts. Password hashes are pre-computed Argon2id PHC strings committed in
  the migration; plaintext development passwords are documented only in `.env.example` and
  `README.md` as placeholders.
- **Rationale**: The spec assumes seeded accounts so the system works right after setup.
  Committing pre-computed *hashes* does not violate FR-018 — no plaintext is stored, and
  the values are development-only. A CLI seeder was rejected because it adds a binary and
  a step to the setup path.
- **Alternatives considered**: A `bin/seed.rs` CLI (rejected — extra setup step), auto-seed
  on first boot (rejected — surprising behaviour in production), no seed (rejected —
  contradicts the stated assumption).

## R14. Dependency approval (APPROVED 2026-12-15)

The request says: *"Ask before adding any dependency not listed in this prompt."* The prompt
names Axum, Tokio, PostgreSQL, SQLx. Everything else below is **not** listed, so it was put
up for sign-off. **The user approved the full list on 2026-12-15.**

| Crate | Why it is needed | Could be dropped? |
| --- | --- | --- |
| `serde`, `serde_json` | Request/response bodies | No — Axum's JSON support requires them |
| `uuid` (v4, serde) | Primary keys | No — sensible alternative to integer ids |
| `chrono` (serde) | `TIMESTAMPTZ` mapping | No — required by the `sqlx` chrono feature |
| `argon2` | Password hashing | No — explicitly named in the request |
| `jsonwebtoken` | Issuing/verifying tokens | Only by swapping to opaque tokens |
| `thiserror` | `ApiError` ergonomics | Could be hand-written |
| `tower-http` (trace) | Request tracing | Could be dropped, losing request logs |
| `tracing`, `tracing-subscriber` | Structured logs | Could be dropped |
| `dotenvy` | Load `.env` locally | Could be dropped; breaks local DX |
| `rand` | Salt generation | No — Argon2 salt needs an RNG |

**Status**: ✅ **Approved by the user on 2026-12-15.** All twelve crates are cleared for
`Cargo.toml`. Trailing note: pin exact minor versions in `Cargo.toml` and commit
`Cargo.lock`, so a fresh clone resolves the same graph.

## R15. Toolchain and environment facts

- `rustc 1.100.1`, `cargo 1.100.1` installed locally; the parent crate uses
  `edition = "2024"`.
- **PostgreSQL 17 runs on the user's VPS**, not locally. The connection string is supplied
  later by the user in `.env` at the repository root as `DATABASE_URL`. Nothing in the repo
  hardcodes it (FR-019).
- **Docker is not used for this project.** No container harness in the plan or the
  quickstart.
- **`sqlx-cli` is not installed.** `sqlx migrate run` is a stated done-when criterion, so
  install it once with
  `cargo install sqlx-cli --no-default-features --features postgres,rustls`.
  Everything else in the build needs no extra tooling.
- **Network dependency**: the VPS database must be reachable from the dev machine (host,
  port, and `pg_hba.conf` allowing the dev IP). This is the one setup item that can fail for
  reasons outside the codebase.
