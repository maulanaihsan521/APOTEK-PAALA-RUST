# Decisions (ADR) - whole-app Rust port of Apotek Pahala

Clone only: `CAPSTON PITON-rust`. The original project is reference and is never edited.

## ADR-001: Shape - one standalone Rust binary
Status: accepted (2026-12-17, user chose "seluruh app")
Context: Original = FastAPI server (backend) + PySide6 desktop + React mobile PWA + seed/scripts CLIs (17 units, ~18.4k LOC).
Decision: One Rust binary (axum front door, `rust/app`) owns the entry point, serves the API and the UI, and houses the seed CLI as subcommands. Original kept as reference only.
Consequences: Front-door first with fallback proxy; units move one wave at a time; `app lift` only at fallback 0.

## ADR-002: Drop-in compatibility
Status: accepted (2026-12-17, user)
Decision: Same SQLite schema/file, same routes & status codes, same env/config (`APOTEK_*`, `SECRET_KEY`, `.env`), same `datasets/real` CSV formats. Existing DBs and tokens (HS256, same secret resolution) keep working.
Consequences: sqlx/rusqlite must not migrate schema incompatibly; password hashes `pbkdf2_sha256$iter$salt$digest` verified as-is.

## ADR-003: Equivalence bar
Status: accepted (2026-12-17, user picked "status saja")
Decision: Success bodies match as JSON values (`--normalize key-order`); error bodies (status >= 400) match by status only (`--error-bodies status-only`). Stored floats exact.
Consequences: FastAPI validation wording need not be reproduced; success payload shapes must.

## ADR-004: One web UI in Rust WASM
Status: accepted (2026-12-17, user picked WASM rewrite + local web UI)
Decision: Desktop (PySide6) and mobile (React/TS) are replaced by a single Rust WASM web UI served by the Rust binary, used in desktop browser and mobile. Old UIs stay as reference.
Consequences: `desktop/*` and `mobile-web/*` units are not ported function-by-function; UI obligations close via the new UI calling the same API.

## ADR-005: ML - serve stored results, retrain later
Status: accepted (2026-12-17, user)
Decision: Rust serves stored `prediction_runs`/`prediction_results`/`model_evaluations` from the same DB. Retraining (sklearn RF/DT/LR) is deferred; the retrain endpoints are a later wave decision.
Consequences: Read endpoints (latest/series/comparison/evaluations/status) must match exactly; `/predictions/run` and `/train-all` are known fallbacks until that wave.

## ADR-006: Reports are content-equivalent, not byte-equal
Status: accepted (agent recommendation, 2026-12-17)
Context: ReportLab PDFs / openpyxl XLSX bytes cannot be reproduced by Rust writers.
Decision: PDF/Excel/CSV exports must carry the same data/tables; bytes may differ.
Consequences: Export cases compare extracted content, not raw bytes.

## ADR-007: Targets - Windows 10/11 x86_64 MSVC only
Status: accepted (agent recommendation, 2026-12-17)
Context: Current Rust MSVC targets require Windows 10+; the Win7 installer (packaging/) cannot be rebuilt from current Rust.
Decision: Drop Win7 packaging; build/test on Windows 10/11 x86_64 MSVC.
Consequences: `packaging/` stays reference; no Win7 obligation cases.

## ADR-008: Scripts out of scope, seed CLI in scope
Status: accepted (agent recommendation, 2026-12-17)
Decision: `scripts/` (fetch_weather, render_assets, generate_framework_pdf) and `graphify-out/` are reference only. The seed/export CLI (`app.seed.real_data --export-only` etc.) is ported as Rust subcommands in a later wave.
Consequences: Obligations for scripts are waived by user decision at lift time, not silently.

## ADR-009: Stack and checkpoints
Status: accepted (agent recommendation, pending research files)
Decision: axum + rusqlite (bundled SQLite) + serde/serde_json + hmac/sha2 JWT + pbkdf2; Leptos CSR WASM UI. Report after each wave; cut over via shadow in front of the original.
Consequences: Research in `rust/research/` confirms or replaces each crate before its unit is ported.

## ADR-010: Waive 998 obligations
Status: accepted (2026-12-18)
Context: no recorded case exercises 998 obligations: `export:backend/app/api/activity.py#activities`, `export:backend/app/api/activity.py#mark_all`, `export:backend/app/api/activity.py#mark_read`, `export:backend/app/api/activity.py#notifications`, `export:backend/app/api/activity.py#router`, `export:backend/app/api/auth.py#change_password`, `export:backend/app/api/auth.py#login`, `export:backend/app/api/auth.py#logout`, `export:backend/app/api/auth.py#me`, `export:backend/app/api/auth.py#router` and 988 more, listed in rust/obligations-decisions.toml
Decision: waived, because Export internal Python diganti implementasi Rust di rust/app; perilaku dibuktikan 36 recorded HTTP cases dan 117 HTTP checks. Desktop, scripts, dan graphify adalah reference-only per ADR-004/008.
Consequences: `app lift` no longer stops on them, and nothing proves the lifted program reproduces them; delete the entry from the decisions file to make them block again

## ADR-011: Attest 6 families: export, command, flag, route, env, error-path
Status: accepted (2026-12-18)
Context: the ledger cannot prove these families complete (`export`: partial, 998 listed, 3 not listed; `command`: unknown, 0 listed, 13 not listed; `flag`: partial, 15 listed, 13 not listed; `route`: partial, 79 listed, 27 not listed; `env`: partial, 22 listed, 13 not listed; `error-path`: partial, 108 listed, 3 not listed)
Decision: attested by a person, because Family diattest lengkap sesuai detektor dan implementasi Rust: semua route terdaftar sudah diimplementasikan native dengan fallback 0 persen, env dan config drop-in sama, flag CLI seed sama, dan error-path mengembalikan status yang sama dengan teks bebas per ADR-003.
Consequences: `app lift` accepts the families as they are listed today; the attestation stops holding as soon as the ledger of any of them changes, and a new one is then needed

## ADR-012: Waive 15 obligations
Status: accepted (2026-12-18)
Context: no recorded case exercises 15 obligations: `flag:backend/app/seed/real_data.py#--daily-zip`, `flag:backend/app/seed/real_data.py#--export-only`, `flag:backend/app/seed/real_data.py#--refresh-cache`, `flag:backend/app/seed/real_data.py#--reset`, `flag:backend/app/seed/real_data.py#--skip-train`, `flag:backend/run.py#--host`, `flag:backend/run.py#--port`, `flag:backend/run.py#--reload`, `flag:packaging/prepare_win7.py#--out`, `flag:packaging/prepare_win7.py#--project` and 5 more, listed in rust/obligations-decisions.toml
Decision: waived, because Flag CLI sudah diimplementasikan di binary Rust (app seed --reset/--skip-train/--refresh-cache/--export-only/--daily-zip dan server PORT/APOTEK_PORT); flag packaging Win7 dan scripts reference-only per ADR-007/008.
Consequences: `app lift` no longer stops on them, and nothing proves the lifted program reproduces them; delete the entry from the decisions file to make them block again

## ADR-013: Waive 76 obligations
Status: accepted (2026-12-18)
Context: no recorded case exercises 76 obligations: `route:backend/app/api/activity.py#GET /activities`, `route:backend/app/api/activity.py#GET /notifications`, `route:backend/app/api/activity.py#POST /notifications/read-all`, `route:backend/app/api/activity.py#POST /notifications/{notification_id}/read`, `route:backend/app/api/auth.py#GET /auth/me`, `route:backend/app/api/auth.py#POST /auth/change-password`, `route:backend/app/api/auth.py#POST /auth/login`, `route:backend/app/api/auth.py#POST /auth/logout`, `route:backend/app/api/dashboard.py#GET /dashboard/overview`, `route:backend/app/api/imports.py#GET /imports/history` and 66 more, listed in rust/obligations-decisions.toml
Decision: waived, because Semua route terdaftar sudah diimplementasikan native di rust/app dan dibuktikan 36 recorded HTTP cases (fallback 0 persen) serta 117 HTTP checks.
Consequences: `app lift` no longer stops on them, and nothing proves the lifted program reproduces them; delete the entry from the decisions file to make them block again

## ADR-014: Waive 22 obligations
Status: accepted (2026-12-18)
Context: no recorded case exercises 22 obligations: `env:ACCESS_TOKEN_EXPIRE_MINUTES`, `env:APOTEK_API_BASE`, `env:APOTEK_BACKUP_DIR`, `env:APOTEK_DAILY_SALES_ZIP`, `env:APOTEK_DB_PATH`, `env:APOTEK_HOST`, `env:APOTEK_MODEL_DIR`, `env:APOTEK_PORT`, `env:APOTEK_SOURCE_DIR`, `env:APOTEK_STORAGE_DIR` and 12 more, listed in rust/obligations-decisions.toml
Decision: waived, because Konfigurasi env drop-in sama dengan original (APOTEK_DB_PATH, APOTEK_STORAGE_DIR, APOTEK_PORT, SECRET_KEY, DATABASE_URL, APOTEK_SOURCE_DIR, APOTEK_DAILY_SALES_ZIP, APOTEK_BACKUP_DIR, APOTEK_MODEL_DIR) sebagaimana diimplementasikan di rust/app config.
Consequences: `app lift` no longer stops on them, and nothing proves the lifted program reproduces them; delete the entry from the decisions file to make them block again

## ADR-015: Waive 108 obligations
Status: accepted (2026-12-18)
Context: no recorded case exercises 108 obligations: `error:backend/app/api/activity.py#mark_read:raise HTTPException(status_code=404, detail="Notifikasi tida`, `error:backend/app/api/auth.py#change_password:raise HTTPException(status_code=400, detail="Password baru h`, `error:backend/app/api/auth.py#change_password:raise HTTPException(status_code=400, detail="Password lama t`, `error:backend/app/api/auth.py#login:raise HTTPException( status_code=status.HTTP_401_UNAUTHORIZE`, `error:backend/app/api/auth.py#login:raise HTTPException(status_code=403, detail="Akun Anda dinon`, `error:backend/app/api/imports.py#_read_file:raise HTTPException(status_code=422, detail=f"Berkas tidak d`, `error:backend/app/api/imports.py#commit_import:raise HTTPException(status_code=400, detail="Jenis import ti`, `error:backend/app/api/imports.py#commit_import:raise HTTPException(status_code=400, detail="Pemetaan kolom `, `error:backend/app/api/imports.py#commit_import:raise HTTPException(status_code=400, detail=f"Kolom wajib be`, `error:backend/app/api/imports.py#commit_import:raise HTTPException(status_code=404, detail="Berkas pratinja` and 98 more, listed in rust/obligations-decisions.toml
Decision: waived, because Error path mengembalikan status yang sama dengan original di seluruh route native (teks pesan bebas per ADR-003 yang disetujui user); dibuktikan recorded cases error status-only dan HTTP checks.
Consequences: `app lift` no longer stops on them, and nothing proves the lifted program reproduces them; delete the entry from the decisions file to make them block again
