//! Request and response types with explicit validators. Phase 2 (T019).
//!
//! Rules (data-model.md, quoted verbatim): `username` 3–50 chars, `password` min 8,
//! `item_name` trimmed 1–200, `price_idr` integer `> 0`, `reason` trimmed 1–1000,
//! `rejection_reason` trimmed 1–1000. Plus the `Page<T>` envelope with `page` default 1 and
//! `per_page` default 20 clamped to `1..=100`.
