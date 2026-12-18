# Research: HTTP + DB stack (initial notes, agent-written 2026-12-17; subagents hit free-tier limits)
Sources: https://docs.rs/axum , https://docs.rs/rusqlite , https://docs.rs/sqlx , https://docs.rs/jsonwebtoken , https://github.com/tokio-rs/axum
- FastAPI/uvicorn have no 1:1 crate; axum reimplements only the used surface (routes in rust/app), proved by recorded cases (ADR-003: error wording free).
- SQLAlchemy -> rusqlite chosen over sqlx for wave 1: no compile-time DB needed, same SQLite file/schema untouched (ADR-002), synchronous queries per request are fine at this scale. sqlx remains an option if async pooling is needed later.
- Pydantic -> serde structs per endpoint; FastAPI 422 bodies will differ (accepted, ADR-003).
- JWT: hand-rolled HS256 (hmac+sha2+base64url) verified against PyJWT tokens and vice versa in replay (precomputed record tokens validate in Rust; Rust login tokens are accepted by the Python original during fallback-era tests).
- Passwords: passlib-style strings are actually Django-style `pbkdf2_sha256$iter$b64salt$b64digest` (security.py) - verified in Rust login.
Traps: SQLite LIKE is ASCII-only (matches SQLAlchemy ilike on SQLite); bool stored as int; float columns must serialize as f64; multipart import (wave 3) needs axum multipart with 15MB cap.
Fit: axum full for used surface; rusqlite full for schema-compatible CRUD; validation messages partial (by decision).
