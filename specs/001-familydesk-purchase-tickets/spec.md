# Feature Specification: FamilyDesk Purchase Request Ticketing

**Feature Branch**: `001-familydesk-purchase-tickets`

**Created**: 2026-12-15

**Status**: Draft

**Input**: User description: "Build the backend MVP for FamilyDesk, a family purchase request ticketing system. A wife and children request items to buy; the father (Admin) reviews, approves, rejects, purchases, and completes them. Requesters track the status of their own tickets."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Requester submits and tracks a purchase request (Priority: P1)

A family member (wife or child) wants something bought. They sign in, create a request with the item name, price in rupiah, priority, and a reason, then later return to check whether it was approved, still pending, or refused.

**Why this priority**: Submission and status tracking are the whole product. Without them there is no request to review and no reason for any other role to exist.

**Independent Test**: Sign in as a requester, create one request, then open the requester's own list and confirm the new request appears with its status and details.

**Acceptance Scenarios**:

1. **Given** a signed-in requester, **When** they submit a request with item name, price, priority, and reason, **Then** the request is stored with status `PENDING` and returned with its identifier and creation time.
2. **Given** a requester with existing requests, **When** they list their requests, **Then** they see only requests they created, never another family member's.
3. **Given** a requester, **When** they open one of their own requests, **Then** they see the full detail plus the chronological history of status changes.
4. **Given** a requester who did not create a request, **When** they open that request's detail, **Then** access is denied and nothing is revealed about its contents.

---

### User Story 2 - Admin reviews and decides on pending requests (Priority: P2)

The father signs in, sees everything waiting for a decision, and either approves a request or rejects it with a written reason the requester can read.

**Why this priority**: A request that is never decided has no value. This is the first half of the Admin journey and the point at which requesters learn the outcome.

**Independent Test**: With at least one pending request, sign in as Admin, list pending requests, approve one and reject another with a reason, then confirm both requesters see the resulting statuses.

**Acceptance Scenarios**:

1. **Given** an Admin, **When** they list pending requests, **Then** they see all requests currently awaiting a decision, from every requester.
2. **Given** a `PENDING` request, **When** the Admin approves it, **Then** its status becomes `APPROVED` and the change is recorded in its history.
3. **Given** a `PENDING` request, **When** the Admin rejects it with a non-empty reason, **Then** its status becomes `REJECTED`, the reason is stored, and the change is recorded in its history.
4. **Given** a `PENDING` request, **When** the Admin attempts to reject it without a reason, **Then** the request is refused with a clear error and the request stays `PENDING`.
5. **Given** a requester who is not an Admin, **When** they attempt to approve or reject any request, **Then** the action is denied and no state changes.

---

### User Story 3 - Admin carries an approved request through purchase to completion (Priority: P3)

Once the father has approved a request, he buys the item and records that it is being purchased, then marks it complete when it is handed over, so the requester can see the item is on its way and then done.

**Why this priority**: Approval alone leaves requesters guessing. This closes the loop and makes the status tracker trustworthy.

**Independent Test**: With an approved request, sign in as Admin, move it to in-progress, then to completed, and confirm the requester sees both status changes in order.

**Acceptance Scenarios**:

1. **Given** an `APPROVED` request, **When** the Admin starts the purchase, **Then** its status becomes `IN_PROGRESS` and the change is recorded in its history.
2. **Given an** `IN_PROGRESS` request, **When** the Admin marks it completed, **Then** its status becomes `COMPLETED` and the change is recorded in its history.
3. **Given** a `PENDING` request, **When** the Admin attempts to start the purchase or complete it, **Then** the action is refused with a clear error and the request is unchanged.
4. **Given** a requester who is not an Admin, **When** they attempt any purchase or completion step, **Then** the action is denied and no state changes.

---

### User Story 4 - Requester withdraws their own pending request (Priority: P4)

A child changes their mind and withdraws a request before anyone has acted on it.

**Why this priority**: A useful escape hatch that keeps the queue clean, but the product works without it.

**Independent Test**: Create a request as a requester, withdraw it while pending, and confirm the status reads cancelled and the history shows the withdrawal.

**Acceptance Scenarios**:

1. **Given** a `PENDING` request they created, **When** the requester cancels it, **Then** its status becomes `CANCELLED` and the change is recorded in its history.
2. **Given** an `APPROVED` request they created, **When** the requester attempts to cancel it, **Then** the action is refused with a clear error and the request is unchanged.
3. **Given** a request created by someone else, **When** a requester attempts to cancel it, **Then** the action is denied and no state changes.

---

### User Story 5 - Every status change is auditable (Priority: P5)

Anyone looking at a request can see who changed its status, from what, to what, and when, so disagreements about what was decided are settled by the record.

**Why this priority**: Supports trust in the system. Valuable, but it only matters once the flows above exist.

**Independent Test**: Drive a request through approve, purchase, and complete, then open its detail and confirm four ordered history entries ending at `COMPLETED`.

**Acceptance Scenarios**:

1. **Given** any successful status change, **When** the request detail is opened, **Then** the history contains a new entry recording the previous status, the new status, the actor, and the time.
2. **Given** a refused status change, **When** the request detail is opened, **Then** the history is unchanged and the request keeps its original status.

---

### Edge Cases

- A status change that is not allowed by the lifecycle (for example `COMPLETED` back to `PENDING`) is refused with a clear error and leaves the request untouched.
- Two decisions arriving for the same pending request at the same moment: the first wins and the second is refused because the request is no longer pending.
- A rejection reason that is empty or only whitespace is treated as missing and refused.
- A price that is zero, negative, or not a whole number of rupiah is refused on creation.
- An unauthenticated caller hitting any endpoint is refused and learns nothing about existing requests.
- A requester lists requests while owning none: they receive an empty list, not an error.
- A request identifier that does not exist returns the same not-found outcome whether or not the caller is allowed to see it, so existence is not leaked.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: System MUST let a user sign in with their credentials and receive a credential proving their identity for subsequent calls.
- **FR-002**: System MUST support exactly two roles, Admin and Requester, and MUST determine a caller's role from their authenticated identity.
- **FR-003**: System MUST refuse every data-bearing operation to unauthenticated callers.
- **FR-004**: System MUST let a Requester create a request with item name, price in Indonesian rupiah as a whole number, priority (`LOW`, `MEDIUM`, `HIGH`), and a reason.
- **FR-005**: System MUST create new requests in `PENDING` status and record the creating Requester as the request's owner.
- **FR-006**: System MUST let a Requester list their own requests and MUST never include requests owned by anyone else.
- **FR-007**: System MUST let an Admin list every request, including a view filtered to those still awaiting a decision.
- **FR-008**: System MUST return a request's detail, including its full ordered status history, to its owner or to an Admin.
- **FR-009**: System MUST refuse request detail to any Requester who is not the owner.
- **FR-010**: System MUST enforce the allowed status transitions in one authoritative place: `PENDING` to `APPROVED`, `PENDING` to `REJECTED`, `PENDING` to `CANCELLED`, `APPROVED` to `IN_PROGRESS`, and `IN_PROGRESS` to `COMPLETED`.
- **FR-011**: System MUST refuse any transition not listed in FR-010 with a clear error and MUST leave the request unchanged.
- **FR-012**: System MUST restrict approval and rejection to Admins.
- **FR-013**: System MUST restrict the move to `IN_PROGRESS` and to `COMPLETED` to Admins.
- **FR-014**: System MUST restrict cancellation to the Requester who owns the request, and only while it is `PENDING`.
- **FR-015**: System MUST require a non-empty reason whenever a request is rejected, and MUST refuse the rejection otherwise.
- **FR-016**: System MUST record every applied status change as a history entry capturing the previous status, the new status, the acting user, and the time.
- **FR-017**: System MUST return errors in one consistent response shape across all endpoints, carrying a stable machine-readable code and a human-readable message.
- **FR-018**: System MUST store user passwords only as a strong one-way hash and MUST never persist or return plaintext passwords.
- **FR-019**: System MUST read its database connection details from environment configuration and MUST NOT contain hardcoded credentials.
- **FR-020**: System MUST expose its operations as a networked request/response interface consumable by a separate client, and no client interface is built as part of this feature.

### Key Entities *(include if feature involves data)*

- **User**: A family member who signs in. Holds a name, sign-in credentials, and exactly one role (Admin or Requester). Owns zero or more requests.
- **Ticket**: A purchase request. Holds item name, price as a whole number of rupiah, priority, the requester's reason, current status, the owning Requester, and creation and update times. Belongs to exactly one User and has many history entries.
- **Ticket Status**: One of `PENDING`, `APPROVED`, `REJECTED`, `CANCELLED`, `IN_PROGRESS`, `COMPLETED`. Governs which actions are available on a ticket.
- **Ticket History Entry**: An immutable record of one applied status change. Holds the ticket it belongs to, the previous status, the new status, the acting User, and the time of the change.
- **Rejection Reason**: Free text supplied by an Admin at the moment of rejection, stored with the ticket and visible to its owner.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A requester can go from signed in to a submitted request in under one minute without assistance.
- **SC-002**: 100% of status changes attempted against the documented lifecycle are refused, with the ticket left in its prior status and its history unchanged.
- **SC-003**: 100% of attempts to reject without a reason are refused, and no ticket reaches a rejected state without one.
- **SC-004**: 100% of attempts by a requester to approve, reject, purchase, complete, or view another family member's request are denied, and no data about those requests is returned.
- **SC-005**: Every successful status change is visible in that ticket's history on the next read, with actor and time, for 100% of changes.
- **SC-006**: A requester checking on their request can tell what happened to it and why without asking anyone else.
- **SC-007**: No password is ever recoverable in plaintext from stored data or from any response.

## Assumptions

- **Sign-in mechanism**: The story is silent on authentication, so token-based sign-in (JWT) is assumed, with the token presented on every request and carrying the caller's identity and role.
- **Seeded accounts**: A small set of accounts, one Admin and at least two Requesters, is created by a data migration so the system is usable immediately after setup.
- **Price handling**: Prices are whole rupiah; no cents, no currency conversion, and no multi-currency support.
- **Reason on creation**: The requester's reason at creation is required, separate from the Admin's rejection reason.
- **Priority meaning**: Priority is a label only and does not reorder or gate any queue in this MVP.
- **List sizing**: List endpoints return a bounded page of results with a default page size, ordered newest first, so responses stay small as history grows.
- **Time handling**: Timestamps are stored and returned in UTC in a standard machine-readable format.
- **Single family instance**: One deployment serves one family; there are no tenant or household boundaries beyond the roles above.
- **Technical stack is fixed by the request** (Rust, Axum, Tokio, PostgreSQL, SQLx) and is treated as a delivery constraint recorded in the plan, not as a product requirement.
- **Out of scope**: WhatsApp notifications, comments on tickets, budget tracking, Redis, and any frontend or client interface. These are explicitly excluded from this feature.
- **No self-service account management**: Sign-up, password reset, and profile editing are not part of this MVP; accounts come from the seed migration.
