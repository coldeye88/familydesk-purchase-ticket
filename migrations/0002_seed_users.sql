-- FamilyDesk — seeded development accounts (T010, research.md R13).
--
-- One ADMIN (the father) and two REQUESTERs (wife, child) so the system is usable
-- immediately after `sqlx migrate run`.
--
-- FR-018: only Argon2id PHC hashes are stored. The plaintext development passwords are
-- documented in README.md as placeholders and are never persisted anywhere.
--
--   admin / dev-password-admin
--   alice / dev-password-alice   (the wife)
--   bob   / dev-password-bob     (the child)

INSERT INTO users (username, password_hash, display_name, role)
VALUES
    (
        'admin',
        '$argon2id$v=19$m=19456,t=2,p=1$CmcK7b7H7J31mU9PFWXzfg$PgEGWYDf+oiKj3orwA/CMNijktnP2+a7QUqw4l+uTeo',
        'Dad',
        'ADMIN'
    ),
    (
        'alice',
        '$argon2id$v=19$m=19456,t=2,p=1$97Q1Ab/B3YQBbHGCptE3Zw$2lThpxOuStBw5gMM/U4vpDAvycAuv43cq05qc7dC3/I',
        'Alice',
        'REQUESTER'
    ),
    (
        'bob',
        '$argon2id$v=19$m=19456,t=2,p=1$XTefXuX8ZozbcmXYk0Flqg$6U/DVT3YpyVP2poJvdsh5rp1NU/GL4e3Fm6v2KuNvs8',
        'Bob',
        'REQUESTER'
    )
ON CONFLICT (username) DO NOTHING;
