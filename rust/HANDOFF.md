# HANDOFF - whole-app Rust port (checkpoint wave 1, 2026-12-17)

## Where it stands
- Clone only: `CAPSTON PITON-rust`. Original project untouched (verify: its git status shows only 2 pre-existing untracked user files).
- Decisions: rust/DECISIONS.md (ADR-001..009). Plan/states: rust/MAP.md. Research: rust/research/.
- Recorded cases: rust/app-cases/http (36 cases, read-only + login last). Record env: SECRET_KEY=record-secret-key-for-rust-port-0001 APOTEK_DB_PATH=storage/record-pristine.db APOTEK_STORAGE_DIR=storage, --fresh storage/record-pristine.db, --error-bodies status-only, --normalize key-order --normalize timestamps. Regenerate inputs with rust/make_inputs.py.
- Front door: rust/app (axum). Replay with the Rust binary: 36/36 passed, fallback rate 75% (27/36).
- Native already (no fallback): GET /health, /api/health, /api/app-info, /api/settings/app-info, POST /api/auth/login, GET /api/auth/me, GET /api/medicines, /api/medicines/categories, /api/medicines/{id}.
- Earlier unit: backend/rust/parse-qty-rs gate-passed and enabled in clone backend (seed import path).

## Next (in order)
1. Wave 1 rest: predictions stored reads (options/latest/comparison/evaluations/model-status, then series weekly aggregation), sales list/summary, weather list/summary, inventory list/summary/movements, users list, notifications, activities, imports/history, procurement latest/list, reports types/range/summary - implement in rust/app/src/native.rs style (auth::authenticate + rusqlite), replay --build after each batch, watch fallback rate fall per route.
2. Wave 2: writes (medicines/sales/weather/users CRUD, inventory adjust, procurement generate/approve/edit, settings PUTs, notifications read, auth change-password/logout) + activity log + notify semantics from services.
3. Wave 3: imports preview/commit (multipart), exports (CSV/PDF/XLSX content-equivalent, ADR-006), seed CLI subcommands in rust/app, backup/restore endpoints.
4. Wave 4: Leptos CSR UI in rust/app (served static WASM), replacing mobile-web/dist serving; desktop PySide stays reference.
5. Wave 5: obligations --check (user waives/attests items one by one), fallback journal, app lift, shadow cutover.

## Known blockers / traps
- GET /api/settings includes DB size/mtime - recorded values vary; keep proxied or normalize before nativizing.
- /api/openapi.json + /api/docs have no Rust equivalent content; needs a user decision at lift.
- ML retrain endpoints fall back until the retrain wave (ADR-005); series endpoint rebuilds weekly aggregates from sales in Rust.
- units/mod.rs is hand-edited (front-door generated file says wire rewrites it); if `app wire` is used later, move native routes into the wired unit glue first.
- Load skill `rust-anything` + read rust/MAP.md, rust/DECISIONS.md, rust/HANDOFF.md before continuing.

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

## Review & iteration checkpoint (2026-12-18)
- Process sweep: no app.exe/python run.py left running; ports 8000/18123-18126 free.
- fmt: app + ui clean. Clippy: app 0 warnings, ui (wasm32) 0 warnings after fixes (crate-level style allows in rust/app/src/main.rs header; substantive lints fixed manually incl. auth HMAC expect removed).
- Rebuilds: debug + release app, WASM ui + wasm-bindgen dist regenerated.
- Regression: app replay (release binary) 36/36 fallback 0.0%; verify_writes.py 117/117; ui_test /ui/ + ui.js + ui_bg.wasm (application/wasm) OK; parse-qty gate passed.
- Native Windows: release binary run from %TEMP% cwd against a DB copy - health/login/ui all 200.
- Panic audit: all unwrap() sites in rust/app are guarded (empty-collection checks); remaining expect() are startup-only (bind/serve/signal).

## Native desktop (2026-12-18)
- rust/desktop: egui native Windows app (apotek-desktop.exe), login + 9 tab modul read-only via HTTP ke server Rust; auto-start apotek-server.exe di folder yang sama bila server belum jalan (tidak mematikan server yang sudah jalan saat GUI ditutup). Dist: rust/desktop/dist/{apotek-desktop.exe, apotek-server.exe}. Window title: Apotek Pahala - Pharmacy Intelligence.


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
