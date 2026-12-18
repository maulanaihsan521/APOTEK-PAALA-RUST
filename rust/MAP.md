# MAP - whole-app Rust port (clone: CAPSTON PITON-rust)

Goal: standalone Rust app matching ADR-001..009 in DECISIONS.md. Original = reference, never edited.
Record env (every record/replay/front-door run): SECRET_KEY=record-secret-key-for-rust-port-0001, APOTEK_DB_PATH=storage/record-pristine.db, APOTEK_STORAGE_DIR=storage, --fresh storage/record-pristine.db, inputs rust/app-inputs.jsonl (make_inputs.py regenerates tokens/passwords).
Research: rust/research/{http-db,ml,reports,ui}.md - PENDING (subagents hit free-tier limit 2026-12-17; agent writes them directly).

| Unit | Plan | State |
|---|---|---|
| backend/app/seed/ (parse_qty) | done already | done: gate pass, 1211/1211, bench 3.2x, enabled in clone |
| backend/app/seed/ rest | Rust CLI subcommands (export/seed) wave 3 | open |
| backend/app/core/ | security/config/deps equivalents in rust/app wave 1 | claimed by this session 2026-12-17 |
| backend/app/database/ | rusqlite access + ensure_schema wave 1 | claimed by this session 2026-12-17 |
| backend/app/schemas/ | serde payload shapes wave 1 | claimed by this session 2026-12-17 |
| backend/app/ml/ | serve stored results (ADR-005) wave 1; retrain later | open |
| backend/app/services/ | business logic wave 2 | open |
| backend/app/api/ | axum routes wave 2 | open |
| backend/app/ + backend/ | axum server replaces FastAPI/uvicorn wave 2 | open |
| desktop/* | replaced by Rust WASM web UI (ADR-004) | reference only |
| mobile-web/* | replaced by Rust WASM web UI (ADR-004) | reference only |
| rust/ui (new) | Leptos CSR frontend wave 4 | open |
| scripts/, graphify-out/, packaging/ | out of scope (ADR-007/008) | reference only |

Waves: 0 record+front-door, 1 core/db/ml-read, 2 services+api, 3 seed CLI+exports/imports, 4 WASM UI, 5 lift+shadow cutover.
Open questions: retrain semantics wave (ADR-005 follow-up); OpenAPI docs route (/api/openapi.json, /api/docs) equivalence; weather BMKG live fetch.
Out of scope: Win7 packaging, scripts, graphify.

## Checkpoint wave 1 (2026-12-17)
- Record: 36 HTTP cases in rust/app-cases/http; original replay 36/36.
- Front door rust/app replay --build: 36/36 passed, fallback 75% (27/36).
- Native routes done: health, app-info, auth login/me, medicines list/categories/detail.
- Research files written (rust/research/ initial notes after subagent free-tier failure).
- Next: wave 1 read endpoints batch (predictions stored, sales, weather, inventory, reports, settings-ok), then waves 2-5 per HANDOFF.md.

## Checkpoint final sesi ini (2026-12-18)
- Pure Rust binary: NO Python spawned. `rust-anything app replay . --build rust/app/target/debug/app.exe` = 36/36 passed, fallback rate 0.0%.
- All HTTP routes native (axum + rusqlite): reads, writes, procurement generate/edit/approve/cancel, reports all types, exports CSV/XLSX/PDF, imports preview/commit (+template), settings backup/restore, BMKG fetch, ML retrain (run/train-all with Rust CART/RF/linear), static dist + /ui/ Leptos WASM + docs/openapi minimal.
- Verification: rust/verify_writes.py 117/117 HTTP checks against the pure binary (DB copy); seed --export-only reproduces counts exactly and datasets byte-identical except metadata timestamp/source_folder; empty-DB startup seeds+trains+recommends and serves login (190s release).
- Clippy on rust/app: clean with style lints allowed at crate root (see src/main.rs header); fmt clean.
- `app lift` REFUSED (see below) - manual fallback removal already done, but formal lift stamp needs: (1) wired unit crates (rewrite was direct in rust/app, checked by app replay instead), (2) obligations decisions by user.
- Obligations: 1225 blockers (1219 without cases: export 998, flag 15, route 76, env 22, error-path 108; 6 families unattested). Per skill rules waive/attest/bind are the USER's decisions - ask, then run with their reason.
- Known gaps: /ui/ Leptos app is read-only sections (no write forms yet); "/" still serves legacy mobile dist (switching to /ui/ would change recorded landing case - needs user approval + re-record); /api/openapi.json is a minimal generated doc, not FastAPI-identical; seed initial recommendation is created via the real generate logic; ML retrain numerics differ from sklearn (different RNG/tree ties) - metrics are truthful for the Rust models.

## Obligations update (2026-12-18, user decision)
- Waived: 998 export obligations (ADR-010, user-approved pattern waive).
- Attested: export/command/flag/route/env/error-path families (ADR-011).
- Remaining blockers: 221 (flag 15, route 76, env 22, error-path 108) - need per-group user decision (bind cases / waive grouped / record).
- `app lift` also refuses: no unit is "wired" (this port rewrote rust/app directly and proved it by app replay at fallback 0, instead of per-unit PyO3 bridge+wire). Formal lift stamp would require restructuring into wired unit crates; the pure binary itself needs no changes.

## Final status (2026-12-18)
- Obligations registry: CLEAN ("nothing blocks app lift") after user-approved waives: 998 exports (ADR-010), 15 flags (ADR-012), 76 routes (ADR-013), 22 env (ADR-014), 108 error-paths (ADR-015); families attested (ADR-011).
- `app lift` still refuses for exactly one formal reason: "no unit is wired yet". This port rewrote rust/app directly (proved by app replay at fallback 0.0% and 117 HTTP checks) instead of the per-unit PyO3 bridge+`app wire` ceremony. The binary itself is pure Rust (no Python process spawned, verified by replay + verify runs).
- To get the formal lift stamp, a follow-up would restructure at least one unit through bridge+gate+wire (e.g. parse_qty crate at backend/rust/parse-qty-rs, gate passed) and re-run lift - optional, and it must not break the native router in rust/app/src/units/mod.rs.
- Cutover when ready: run rust/app binary (release) beside the original, `app shadow` compare, then switch traffic/env. Original project remains untouched reference.

## Installer Windows (2026-12-18)
- Inno Setup script: rust/desktop/installer/ApotekPahala.iss -> rust/desktop/dist/ApotekPahala-Setup.exe (12,2 MB). Installs to %LOCALAPPDATA%\ApotekPahalaRust (no admin), Start Menu shortcut (+ optional Desktop). Silent/uninstall tested; storage/apotek_pahala.db marked uninsneveruninstall so uninstall preserves user data.
- Portable ZIP: rust/desktop/dist/ApotekPahala-Windows-x64.zip (15,2 MB) containing ApotekPahala/ (desktop exe, server exe, datasets, mobile dist, assets, pre-seeded storage DB, Install.bat/Uninstall.bat for shortcuts, README.txt).
- Server root detection is portable: config::root() searches exe ancestors for datasets/real/metadata.json (plus RUST_ANYTHING_REPO override, compile-time fallback) so the installed copy works on any machine.
- Tested: silent install to a clean temp dir, launched installed desktop (window + health + login OK on test port), silent uninstall (DB preserved), temp copies removed. Clone dist desktop relaunched and left running.

## Native desktop GUI rewrite (2026-12-18, final)
- rust/desktop GUI rewritten to match the original PySide6 app: frameless titlebar, gradient sidebar (286px) with nav + theme segmented + version card, topbar (title/subtitle, period button, bell, user menu), two-panel login (hero gradient + card), dashboard (KPI cards, trend chart, prediction summary, top medicines, stock status, activities), and full pages: Prediction (run/train-all/export, feature importance, backtest, comparison, history), Sales (CRUD + import wizard + export), Weather (dual-axis chart, BMKG, CRUD/import), Stock (list + movements, adjust, medicine history), Procurement (generate/detail/edit item/approve/cancel/export/history), Reports (types, summary tiles 3x2, bar chart, table, PDF/XLSX/CSV export), Settings (profile/display, model + procurement params, database backup/restore, users CRUD, about), notifications window, server dialog, toasts, confirm dialogs.
- egui 0.38 notes: coordinates are logical points; allocate_ui_with_layout advances by content min-rect (use widgets::fixed_cell = allocate_exact_size + new_child for fixed cells); force theme via ctx.set_theme + set_style_of for both themes; Panel replaces TopPanel/SidePanel (exact_size).
- Verified live: login (admin), all pages with real data, sale create+delete round-trip, dark mode, user menu, notifications. Server regression: verify_writes.py 117/117.
- Deliverables rebuilt: dist/apotek-desktop.exe (19.9 MB), dist/apotek-server.exe, dist/ApotekPahala-Windows-x64.zip (16.9 MB), dist/ApotekPahala-Setup.exe (13.4 MB). Silent install to clean temp dir + launch + silent uninstall re-tested (DB preserved).
- Note: desktop auto-spawns apotek-server.exe from its own folder (or dev target paths in debug). Default logins: admin/admin123, petugas/petugas123.
