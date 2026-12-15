# FamilyDesk Backend

Family purchase request ticketing system. Family members (wife and children) submit
purchase requests; the father (Admin) reviews, approves, rejects, purchases, and completes
them. Requesters track only their own tickets.

Rust · Axum · Tokio · PostgreSQL · SQLx. REST API only — no frontend.

> **Status**: Phase 1 skeleton. The router is empty; endpoints are added in later phases.

## Setup

```bash
cp .env.example .env      # then fill in the real VPS values
cargo install sqlx-cli --no-default-features --features postgres,rustls
sqlx migrate run
cargo run
```

## Environment Variables

| Variable | Required | Description |
| --- | --- | --- |
| `DATABASE_URL` | yes | PostgreSQL 17 connection string on the VPS |
| `TEST_DATABASE_URL` | tests only | Separate database used by `cargo test` |
| `JWT_SECRET` | yes | HS256 signing key, at least 32 bytes |
| `RUST_LOG` | no | `tracing` filter, default `info` |

`.env` is git-ignored. No real credential is ever committed (FR-019).

## Endpoints

_TBD — filled in by T051._
