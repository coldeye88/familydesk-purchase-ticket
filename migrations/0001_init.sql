-- FamilyDesk — initial schema (T007, T008, T009).
--
-- Entities and constraints come from specs/001-familydesk-purchase-tickets/data-model.md.
-- PostgreSQL 17; `gen_random_uuid()` is built in.

-- ---------------------------------------------------------------------------
-- T007 — enumerated types
-- ---------------------------------------------------------------------------

CREATE TYPE user_role AS ENUM ('ADMIN', 'REQUESTER');

CREATE TYPE ticket_priority AS ENUM ('LOW', 'MEDIUM', 'HIGH');

CREATE TYPE ticket_status AS ENUM (
    'PENDING',
    'APPROVED',
    'REJECTED',
    'CANCELLED',
    'IN_PROGRESS',
    'COMPLETED'
);

-- ---------------------------------------------------------------------------
-- T008 — tables and their constraints
-- ---------------------------------------------------------------------------

CREATE TABLE users (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    username      TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    display_name  TEXT NOT NULL,
    role          user_role NOT NULL,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT users_username_not_blank
        CHECK (btrim(username) <> ''),
    CONSTRAINT users_display_name_not_blank
        CHECK (btrim(display_name) <> ''),
    -- FR-018: only Argon2id PHC strings may ever be stored here.
    CONSTRAINT users_password_hash_is_argon2
        CHECK (password_hash LIKE '$argon2%')
);

CREATE TABLE tickets (
    id               UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    item_name        TEXT NOT NULL,
    price_idr        BIGINT NOT NULL,
    priority         ticket_priority NOT NULL,
    reason           TEXT NOT NULL,
    rejection_reason TEXT,
    requester_id     UUID NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    status           ticket_status NOT NULL DEFAULT 'PENDING',
    created_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at       TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT tickets_price_positive
        CHECK (price_idr > 0),
    CONSTRAINT tickets_item_name_not_blank
        CHECK (btrim(item_name) <> ''),
    CONSTRAINT tickets_reason_not_blank
        CHECK (btrim(reason) <> ''),
    -- FR-015 / R8: rejected if and only if a non-empty reason is present.
    CONSTRAINT tickets_rejection_reason_required
        CHECK (
            status <> 'REJECTED'
            OR (rejection_reason IS NOT NULL AND btrim(rejection_reason) <> '')
        ),
    CONSTRAINT tickets_rejection_reason_only_when_rejected
        CHECK (status = 'REJECTED' OR rejection_reason IS NULL)
);

CREATE TABLE ticket_history (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    ticket_id   UUID NOT NULL REFERENCES tickets (id) ON DELETE CASCADE,
    from_status ticket_status,
    to_status   ticket_status NOT NULL,
    actor_id    UUID NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    note        TEXT,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),

    -- A no-op change is not a history entry.
    CONSTRAINT ticket_history_changes_status
        CHECK (from_status IS DISTINCT FROM to_status)
);

-- ---------------------------------------------------------------------------
-- T009 — indexes, updated_at triggers, least-privilege grants
-- ---------------------------------------------------------------------------

-- Case-insensitive login lookup (FR-001).
CREATE UNIQUE INDEX idx_users_username_lower ON users (lower(username));

-- Requester's own list (FR-006).
CREATE INDEX idx_tickets_requester_created
    ON tickets (requester_id, created_at DESC, id DESC);

-- Pending queue and status filters (FR-007).
CREATE INDEX idx_tickets_status_created
    ON tickets (status, created_at DESC, id DESC);

-- Admin's unfiltered list.
CREATE INDEX idx_tickets_created
    ON tickets (created_at DESC, id DESC);

-- Chronological detail view (FR-008).
CREATE INDEX idx_history_ticket_created
    ON ticket_history (ticket_id, created_at ASC, id ASC);

CREATE OR REPLACE FUNCTION set_updated_at()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    NEW.updated_at := now();
    RETURN NEW;
END;
$$;

CREATE TRIGGER users_set_updated_at
    BEFORE UPDATE ON users
    FOR EACH ROW
    EXECUTE FUNCTION set_updated_at();

CREATE TRIGGER tickets_set_updated_at
    BEFORE UPDATE ON tickets
    FOR EACH ROW
    EXECUTE FUNCTION set_updated_at();

-- Least-privilege application role (data-model.md).
--
-- Role creation is cluster-global, so it is guarded for idempotency and wrapped so a
-- database where the migration runner lacks CREATEROLE still applies cleanly.
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'familydesk_app') THEN
        CREATE ROLE familydesk_app NOLOGIN;
    END IF;
EXCEPTION
    WHEN insufficient_privilege THEN
        RAISE NOTICE 'skipping familydesk_app role creation: current role lacks CREATEROLE';
END;
$$;

DO $$
BEGIN
    GRANT SELECT, INSERT, UPDATE ON users TO familydesk_app;
    GRANT SELECT, INSERT, UPDATE ON tickets TO familydesk_app;
    -- Insert-only: history is immutable.
    GRANT SELECT, INSERT ON ticket_history TO familydesk_app;
    GRANT USAGE ON SCHEMA public TO familydesk_app;
EXCEPTION
    WHEN undefined_object OR insufficient_privilege THEN
        RAISE NOTICE 'skipping familydesk_app grants: role or schema unavailable';
END;
$$;
