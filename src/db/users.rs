//! User queries. Phase 2 (T020) implements `find_by_username` (case-insensitive) and
//! `find_by_id`, selecting explicit columns so `password_hash` is loaded only by login.
