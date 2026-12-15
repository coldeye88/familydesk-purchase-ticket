<task>
Build the backend MVP for FamilyDesk, a family purchase request ticketing system. Use Rust, Axum, Tokio, PostgreSQL, and SQLx, exposing a REST API. Do not build the frontend.
</task>

<context>
FamilyDesk lets a wife and children request items to buy, and lets the father (Admin) review, approve, reject, purchase, and complete them. Requesters track the status of their own tickets.

Roles:
- Admin (father): review, approve, reject, update status through purchase and completion.
- Requester (wife and children): create tickets, view and track their own tickets only.

Ticket lifecycle:
- Main flow: PENDING → APPROVED → IN_PROGRESS → COMPLETED
- Alternative flows: PENDING → REJECTED (reason required), PENDING → CANCELLED (requester only)

Each ticket has: item name, price (IDR, integer), priority (LOW, MEDIUM, HIGH), reason, requester, status, and timestamps. Every status change must be recorded in a ticket history.

Example ticket: "Lego Star Wars", Rp450.000, MEDIUM, reason "Birthday gift", created by a child user.
</context>

<scope>
- Work directly in the repository root (`src/`, `migrations/`, `tests/`, `Cargo.toml`). Do NOT create a
  `familydesk-backend/` subdirectory.
- Do NOT create or modify any frontend code.
- Do NOT implement WhatsApp notifications, comments, budget tracking, or Redis. These are out of scope for the MVP.
</scope>

<constraints>
- MUST use Axum for routing and Tokio as the async runtime.
- MUST use SQLx with PostgreSQL. Use SQL migrations.
- MUST enforce role-based authorization on every endpoint. Requesters cannot approve, reject, or change purchase status, and cannot view other users' tickets.
- MUST enforce valid state transitions in one place. Invalid transitions return a clear error and change nothing.
- MUST require a non-empty reason when rejecting a ticket.
- MUST read the database connection string from the environment variable `DATABASE_URL`. NEVER hardcode credentials or commit a `.env` file with real values. Provide a `.env.example` with placeholder values only.
- Hash passwords with a standard password-hashing algorithm such as Argon2. NEVER store plaintext passwords.
- Use a standard error response format for all endpoints.
- Make only the changes this task requires. Do not add features beyond the MVP.
- Ask before adding any dependency not listed in this prompt, or before deleting files.
</constraints>

<endpoints_mvp>
Design the exact routes and request/response shapes yourself, following REST conventions. They must cover:
- Login
- Create a ticket (requester)
- List my tickets (requester sees own; admin sees all)
- Get ticket detail, including history
- List pending tickets (admin)
- Approve a ticket (admin)
- Reject a ticket with reason (admin)
- Start purchase, moving to IN_PROGRESS (admin)
- Complete a ticket (admin)
- Cancel a ticket (requester, only while PENDING and only their own)
</endpoints_mvp>

<assumptions_to_state>
Where the storyboard is silent, choose the simplest reasonable option and list it in your final message. Examples: JWT for auth, seeded admin and requester users created by a migration or CLI command, pagination on list endpoints. Do not ask me these questions; state them instead.
</assumptions_to_state>

<done_when>
- `cargo build` completes with no errors.
- `cargo clippy -- -D warnings` passes.
- `cargo test` passes and includes tests for: every valid transition, every invalid transition being rejected, reject without reason being refused, requester being denied admin actions, and requester being denied viewing another user's ticket.
- Migrations run from empty on a local PostgreSQL instance with `sqlx migrate run`.
- A README lists the setup steps, required environment variables, and every endpoint with a sample request and response.
- Final message contains: the list of changed files, the output of build, clippy, and test, and the list of assumptions you made.
</done_when>

<progress>
Report only milestones and blockers. Do not narrate every file you create.
</progress>