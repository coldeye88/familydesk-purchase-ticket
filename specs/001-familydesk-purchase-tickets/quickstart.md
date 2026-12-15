# Quickstart: FamilyDesk Purchase Request Ticketing

**Feature**: `001-familydesk-purchase-tickets`
**Date**: 2026-12-15

Runnable validation scenarios that prove the feature works end to end. Contracts live in
[`contracts/api.md`](./contracts/api.md); entities and the transition table live in
[`data-model.md`](./data-model.md). This file is a run guide, not an implementation.

---

## Prerequisites

| Tool | Version | Check | Notes |
| --- | --- | --- | --- |
| Rust | 1.100+ | `rustc --version` | ✅ Already installed (1.100.1) |
| Cargo | 1.100+ | `cargo --version` | ✅ Already installed |
| `sqlx-cli` | 0.8 | `sqlx --version` | **Not installed** — `cargo install sqlx-cli --no-default-features --features postgres,rustls` |
| `curl` + `jq` | any | `jq --version` | For the smoke script |
| PostgreSQL 17 | reachable | `psql "$DATABASE_URL" -c 'select 1'` | **Runs on the user's VPS.** No Docker. |

> **No Docker.** PostgreSQL lives on the VPS and is reached over the network. The only setup
> step that can fail for reasons outside this repo is network reachability — see §1.

---

## 1. Confirm the VPS database is reachable

You supply the connection string; nothing is hardcoded (FR-019). From your dev machine:

```bash
psql "postgres://<user>:<password>@<vps-host>:5432/familydesk" -c 'select version();'
```

Expected: `PostgreSQL 17.x ...`. If this fails, check on the VPS that PostgreSQL listens on
an address the dev machine can reach (`listen_addresses`) and that `pg_hba.conf` allows your
IP. That is the one external dependency in this feature.

## 2. Configure the environment

All commands run from the **repository root** (there is no subdirectory):

```bash
cp .env.example .env
```

`.env.example` contains placeholders only (FR-019). Fill `.env` with the real VPS values:

```dotenv
# Point at the VPS, not localhost.
DATABASE_URL=postgres://familydesk:CHANGE_ME@vps.example.com:5432/familydesk
# Separate database on the same VPS, used only by `cargo test`.
TEST_DATABASE_URL=postgres://familydesk:CHANGE_ME@vps.example.com:5432/familydesk_test
JWT_SECRET=replace-me-with-a-random-32-byte-secret
RUST_LOG=info
```

`.env` is git-ignored. No real credential is ever committed.

## 3. Run migrations from empty

```bash
sqlx database create
sqlx migrate run
```

Expected: every migration in `migrations/` applies with no error, and `users` holds the
three seeded accounts (`admin`, `alice`, `bob`). Re-running `sqlx migrate run` is a no-op.

To prove "from empty", drop and recreate first:

```bash
sqlx database drop -y && sqlx database create && sqlx migrate run
```

## 4. Build, lint, and test

```bash
cargo build
cargo clippy -- -D warnings
cargo test
```

All three must exit `0`. `cargo test` gives each test binary its own throwaway schema on the
VPS database (R3). With `TEST_DATABASE_URL` unset the database-backed tests skip with a
printed reason instead of failing, so the build stays green offline.

## 5. Start the service

```bash
cargo run
# expected: listening on 0.0.0.0:3000
curl -s localhost:3000/healthz | jq
# expected: { "status": "ok", "database": "ok" }
```

---

## Validation scenarios

Each scenario states what to run and the outcome that proves the corresponding success
criterion. Tokens are captured with `jq -r .token`.

### V1 — Requester submits and tracks a request (SC-001)

```bash
BOB=$(curl -s -X POST localhost:3000/api/v1/auth/login \
  -H 'content-type: application/json' \
  -d '{"username":"bob","password":"dev-password-bob"}' | jq -r .token)

curl -s -X POST localhost:3000/api/v1/tickets \
  -H "authorization: Bearer $BOB" -H 'content-type: application/json' \
  -d '{"item_name":"Lego Star Wars","price_idr":450000,"priority":"MEDIUM","reason":"Birthday gift"}' | jq
```

**Expect**: `201`, `status: "PENDING"`, one history entry with `from_status: null`,
`to_status: "PENDING"`. Then `GET /api/v1/tickets` as `bob` returns exactly this ticket.

### V2 — Requester cannot see another requester's ticket (SC-004)

```bash
ALICE=$(curl -s -X POST localhost:3000/api/v1/auth/login \
  -H 'content-type: application/json' \
  -d '{"username":"alice","password":"dev-password-alice"}' | jq -r .token)

curl -s -o /dev/null -w '%{http_code}\n' \
  localhost:3000/api/v1/tickets/$TICKET_ID -H "authorization: Bearer $ALICE"
```

**Expect**: `404` (never `403`), and `GET /api/v1/tickets` as `alice` does **not**
contain `bob`'s ticket.

### V3 — Requester denied admin actions (SC-004)

```bash
for action in approve reject start-purchase complete; do
  printf '%s -> ' "$action"
  curl -s -o /dev/null -w '%{http_code}\n' -X POST \
    localhost:3000/api/v1/tickets/$TICKET_ID/$action \
    -H "authorization: Bearer $BOB" -H 'content-type: application/json' \
    -d '{"reason":"x"}'
done
```

**Expect**: `403` for all four. Re-reading the ticket shows `PENDING` and unchanged history.

### V4 — Full happy path to completion (SC-005)

```bash
ADMIN=$(curl -s -X POST localhost:3000/api/v1/auth/login \
  -H 'content-type: application/json' \
  -d '{"username":"admin","password":"dev-password-admin"}' | jq -r .token)

# pending queue contains bob's ticket
curl -s localhost:3000/api/v1/tickets/pending -H "authorization: Bearer $ADMIN" | jq '.meta.total'

for action in approve start-purchase complete; do
  curl -s -X POST localhost:3000/api/v1/tickets/$TICKET_ID/$action \
    -H "authorization: Bearer $ADMIN" | jq -r .status
done
```

**Expect**: `total ≥ 1`, then `APPROVED`, `IN_PROGRESS`, `COMPLETED`. `GET` of the ticket
shows four history entries in order, ending `COMPLETED`.

### V5 — Invalid transitions change nothing (SC-002)

```bash
curl -s -X POST localhost:3000/api/v1/tickets/$TICKET_ID/approve \
  -H "authorization: Bearer $ADMIN" | jq
curl -s localhost:3000/api/v1/tickets/$TICKET_ID -H "authorization: Bearer $ADMIN" \
  | jq '.status, (.history|length)'
```

**Expect**: `409` with `error.code = "INVALID_TRANSITION"`, then `COMPLETED` and history
length unchanged at `4`. Walk the full matrix in
[`contracts/api.md`](./contracts/api.md#full-transition-matrix-contract-level-guarantee)
the same way.

### V6 — Rejection requires a reason (SC-003)

```bash
for body in '{}' '{"reason":""}' '{"reason":"   "}'; do
  curl -s -o /dev/null -w '%{http_code} ' -X POST \
    localhost:3000/api/v1/tickets/$PENDING_ID/reject \
    -H "authorization: Bearer $ADMIN" -H 'content-type: application/json' -d "$body"
done
curl -s localhost:3000/api/v1/tickets/$PENDING_ID -H "authorization: Bearer $ADMIN" | jq -r .status
```

**Expect**: `400 400 400`, then the ticket still reads `PENDING`.

With `{"reason":"Not this month."}` the same call returns `200`, `status: "REJECTED"`, and
`rejection_reason` set.

### V7 — Requester cancels only their own pending ticket (SC-002)

```bash
# bob cancels his own pending ticket -> 200 CANCELLED
curl -s -X POST localhost:3000/api/v1/tickets/$BOB_PENDING_ID/cancel \
  -H "authorization: Bearer $BOB" | jq -r .status

# alice cancels bob's ticket -> 404
curl -s -o /dev/null -w '%{http_code}\n' -X POST \
  localhost:3000/api/v1/tickets/$BOB_PENDING_ID/cancel -H "authorization: Bearer $ALICE"
```

**Expect**: `CANCELLED`, then `404`. A second cancel of the now-`CANCELLED` ticket returns
`409`.

### V8 — No plaintext passwords anywhere (SC-007)

```bash
psql "$DATABASE_URL" -c "SELECT username, left(password_hash, 9) FROM users;"
```

**Expect**: every `password_hash` starts with `$argon2id$`. The login response body
contains no password field.

---

## Automated test coverage (maps to `done_when`)

| Test file | Covers |
| --- | --- |
| `tests/transitions.rs` | Every valid transition, every invalid transition (full matrix), history written only on success |
| `tests/validation.rs` | Reject without reason refused; price ≤ 0; empty `item_name`; bad priority |
| `tests/authz.rs` | Requester denied admin actions; requester denied another user's ticket; admin sees all |
| `tests/api_auth.rs` | Login success/failure; unauthenticated access refused |

---

## Teardown

Nothing to tear down: the database is the VPS instance and stays up. `cargo test` drops its
own throwaway schemas. Stop the service with `Ctrl-C`.
