# Graph Report - CAPSTON PITON  (2026-12-17)

## Corpus Check
- 116 files · ~124,299 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 4934 file(s) not represented in the graph (top: .DBF 3979, .NTX 903, .002 27)
- WARNING: 4934 of 5172 files seen (95%) have no supported extractor and are missing from this graph entirely. It may look complete while representing only part of the codebase.

## Summary
- 1913 nodes · 5510 edges · 111 communities (64 shown, 47 thin omitted)
- Extraction: 91% EXTRACTED · 9% INFERRED · 0% AMBIGUOUS · INFERRED: 483 edges (avg confidence: 0.9)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `424b02d9`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- Stock.tsx
- Database Models and Test Fixtures
- .set_busy
- AppShell
- Desktop Pages and Shared UI
- Desktop Chart Components
- Desktop UI Primitives and Pages
- ReportsPage
- Desktop Widgets
- medicines.py
- Settings and Backup API
- Mobile Frontend Dependencies
- Sales and Dashboard API
- Backend Models and Core APIs
- number
- json
- export_service.py
- Real Dataset Importer and ML Training
- Desktop Settings Page
- Desktop Main Window
- Desktop Prediction Page
- Procurement and Activity API
- Desktop API Client
- Desktop Procurement Page
- predictions.py
- Desktop Stock Page
- Desktop Dashboard Page
- Import Wizard API
- Desktop Weather Page
- Desktop Login Page
- Backend Startup and Health
- API Tests and Import Helpers
- models.py
- DashboardPage
- TypeScript Config
- App.tsx
- build_dataset
- Desktop Theme
- User Guide Documentation
- api.py
- daily_sales.py
- Async Worker
- Asset Copy Scripts
- Desktop Preferences and Paths
- Desktop Toast
- Backend Launcher
- Work Log 2026-11-21
- Login Documentation
- Global Error Handlers
- Notification Bell and Navigation
- utils.py
- ui.tsx
- Windows 7 Documentation
- Dashboard.tsx
- README and Project Overview
- ElidedLabel
- api/weather.py
- Architecture Documentation
- schemas.py
- reports_service.py
- Testing Documentation
- .submit
- Windows Run Guide
- generate_framework_pdf.py
- Project Documentation Index
- FormDialog
- render_assets.py
- ImportWizardDialog
- Work Log - Apotek Pahala
- Weather.tsx
- 9. Pengaturan
- Settings.tsx
- dashboard_service.py
- desktop/run.py
- pathlib
- Path
- activity.py
- types.ts
- MedicineDialog
- ApotekDoc
- from_qdate
- dependencies
- SaleDialog
- ._update_from_bmkg
- .__init__
- Membangun ulang paket
- SaleCreate
- _label

## God Nodes (most connected - your core abstractions)
1. `SettingsPage` - 63 edges
2. `ThemedButton` - 59 edges
3. `StockPage` - 46 edges
4. `log_activity()` - 46 edges
5. `ProcurementPage` - 45 edges
6. `Table` - 44 edges
7. `WeatherPage` - 44 edges
8. `cn()` - 44 edges
9. `SalesPage` - 42 edges
10. `User` - 41 edges

## Surprising Connections (you probably didn't know these)
- `8. Auto-update data cuaca BMKG Banjar` --references--> `WeatherPage`  [INFERRED]
  docs/WORK_LOG.md → desktop/app/pages/weather.py
- `6. Alur Desktop` --references--> `ApiClient`  [INFERRED]
  docs/ARSITEKTUR.md → desktop/app/core/api.py
- `2. Review & iterasi aplikasi (detail)` --references--> `UserDialog`  [INFERRED]
  docs/WORK_LOG.md → desktop/app/components/dialogs.py
- `2. Struktur Backend` --references--> `ensure_schema()`  [INFERRED]
  docs/ARSITEKTUR.md → backend/app/database/database.py
- `2. Review & iterasi aplikasi (detail)` --references--> `AsyncRunner`  [INFERRED]
  docs/WORK_LOG.md → desktop/app/core/async_worker.py

## Import Cycles
- None detected.

## Communities (111 total, 47 thin omitted)

### Community 0 - "Stock.tsx"
Cohesion: 0.16
Nodes (34): AppShell(), Card(), ErrorState(), Field(), Input(), Modal(), SearchInput(), SectionTitle() (+26 more)

### Community 1 - "Database Models and Test Fixtures"
Cohesion: 0.09
Nodes (14): change_password(), login(), logout(), me(), user_payload(), list_users(), get_current_user(), require_admin() (+6 more)

### Community 2 - ".set_busy"
Cohesion: 0.13
Nodes (6): bad(), ok(), ok(), task(), bad(), ok()

### Community 3 - "AppShell"
Cohesion: 0.06
Nodes (5): PageScroll, Sidebar, TitleBar, TopBar, AppShell

### Community 4 - "Desktop Pages and Shared UI"
Cohesion: 0.09
Nodes (19): ConfirmDialog, PageBase, Badge, BrandMark, refresh_style(), AsyncRunner, _device_ratio(), icon() (+11 more)

### Community 5 - "Desktop Chart Components"
Cohesion: 0.07
Nodes (9): BarChart, ChartBase, FeatureBars, _font(), ForecastChart, _nice_max(), Sparkline, WeatherChart (+1 more)

### Community 6 - "Desktop UI Primitives and Pages"
Cohesion: 0.12
Nodes (16): ServerDialog, Card, Divider, Field, InlineBanner, SectionHeader, SegmentedControl, StatTile (+8 more)

### Community 8 - "Desktop Widgets"
Cohesion: 0.07
Nodes (8): hand_cursor(), IconButton, NavButton, ResponsiveCardRow, SearchInput, set_variant(), SoftCard, Spinner

### Community 9 - "medicines.py"
Cohesion: 0.34
Nodes (8): categories(), create_medicine(), delete_medicine(), get_medicine(), list_medicines(), medicine_payload(), update_medicine(), Medicine

### Community 10 - "Settings and Backup API"
Cohesion: 0.08
Nodes (33): app_info(), backup_database(), backups(), database_info(), get_app_info(), get_settings(), list_backups(), restore_database() (+25 more)

### Community 11 - "Mobile Frontend Dependencies"
Cohesion: 0.09
Nodes (28): @fontsource-variable/inter@^5.2.8, description, devDependencies, autoprefixer@^10.4.21, postcss@^8.5.6, tailwindcss@^3.4.17, @types/react@^19.1.0, @types/react-dom@^19.1.0 (+20 more)

### Community 12 - "Sales and Dashboard API"
Cohesion: 0.21
Nodes (10): create_sale(), delete_sale(), export_sales(), _filters(), get_sale(), list_sales(), sale_payload(), sales_summary() (+2 more)

### Community 13 - "Backend Models and Core APIs"
Cohesion: 0.21
Nodes (10): adjust_stock(), export_inventory(), _filter_rows(), inventory_summary(), list_inventory(), list_movements(), medicine_history(), get_procurement_assumptions() (+2 more)

### Community 14 - "number"
Cohesion: 0.11
Nodes (9): change_type_label(), format_datetime(), number(), percent(), safe_float(), source_label(), _Field, StockHistoryDialog (+1 more)

### Community 15 - "json"
Cohesion: 0.22
Nodes (4): main(), _chunks(), fetch_chunk(), main()

### Community 16 - "export_service.py"
Cohesion: 0.12
Nodes (7): _bar_chart(), csv_response(), excel_response(), _meta_text(), pdf_response(), _safe_name(), timestamp()

### Community 17 - "Real Dataset Importer and ML Training"
Cohesion: 0.24
Nodes (9): _create_medicines(), _create_messages(), _create_movements(), _create_sales(), _create_settings(), _create_users(), _create_weather(), seed_from_dataset() (+1 more)

### Community 18 - "Desktop Settings Page"
Cohesion: 0.13
Nodes (5): SalesPage, ok(), bad(), ok(), task()

### Community 22 - "Procurement and Activity API"
Cohesion: 0.20
Nodes (19): approve(), cancel(), edit_item(), export_recommendation(), generate(), get_recommendation(), latest_recommendation(), list_recommendations() (+11 more)

### Community 23 - "Desktop API Client"
Cohesion: 0.16
Nodes (4): ApiClient, ApiError, _detail_message(), _extract_filename()

### Community 25 - "predictions.py"
Cohesion: 0.07
Nodes (35): comparison(), evaluation_summary(), export_prediction(), feature_importance(), history(), latest(), model_status(), predict() (+27 more)

### Community 27 - "Desktop Dashboard Page"
Cohesion: 0.08
Nodes (10): NotificationDialog, EmptyState, IconBox, KpiCard, relative_time(), urgency_label(), activity_icon(), clear_layout() (+2 more)

### Community 28 - "Import Wizard API"
Cohesion: 0.15
Nodes (11): commit_import(), download_template(), import_history(), _load_medicine_lookup(), preview_import(), _read_file(), _slug(), _suggest_mapping() (+3 more)

### Community 31 - "Backend Startup and Health"
Cohesion: 0.13
Nodes (7): ensure_schema(), health(), _lan_ip(), landing(), lifespan(), public_app_info(), 2. Struktur Backend

### Community 34 - "models.py"
Cohesion: 0.09
Nodes (21): create_user(), deactivate_user(), update_user(), hash_password(), Base, ImportBatch, Inventory, InventoryMovement (+13 more)

### Community 35 - "DashboardPage"
Cohesion: 0.08
Nodes (7): MiniBars, TrendChart, compact_rupiah(), ActivityDialog, DashboardPage, PeriodDialog, 1. Deep review Desktop lanjutan

### Community 36 - "TypeScript Config"
Cohesion: 0.11
Nodes (17): compilerOptions, allowImportingTsExtensions, isolatedModules, jsx, lib, module, moduleResolution, noEmit (+9 more)

### Community 37 - "App.tsx"
Cohesion: 0.16
Nodes (27): App(), NotFound(), Router(), Splash(), HeaderOrnaments(), LogoMark(), PharmacyIllustration(), BottomNav() (+19 more)

### Community 38 - "build_dataset"
Cohesion: 0.18
Nodes (12): aggregate_observations(), aggregate_purchases(), build_dataset(), dbf_date(), derive_weekly(), export_dataset(), write_csv(), load_source_rows() (+4 more)

### Community 39 - "Desktop Theme"
Cohesion: 0.15
Nodes (4): build_palette(), build_qss(), _ensure_theme_assets(), ThemeManager

### Community 40 - "User Guide Documentation"
Cohesion: 0.12
Nodes (16): 10. Import Data, 11. Backup dan Restore, 12. Notifikasi dan Aktivitas, 13. Pemasangan PWA (Mobile), 14. Pemecahan Masalah, 15. Batasan Data, 2. Ringkasan Dashboard, 3. Prediksi Permintaan (+8 more)

### Community 42 - "daily_sales.py"
Cohesion: 0.11
Nodes (17): aggregate_daily_sales(), iter_dbf_rows(), iter_zip_rows(), load_daily_sales(), _median(), _money(), parse_date8(), parse_dbf_header() (+9 more)

### Community 44 - "Asset Copy Scripts"
Cohesion: 0.15
Nodes (7): here, missing, names, readNode(), root, sourceDir, targetDir

### Community 47 - "Backend Launcher"
Cohesion: 0.20
Nodes (5): BackendLauncher, bad(), ok(), task(), task()

### Community 48 - "Work Log 2026-11-21"
Cohesion: 0.22
Nodes (9): 1. Dataset asli menggantikan data demo, 2026-11-21, 2. Model dan prediksi, 3. Perbaikan backend, 4. UI desktop, 5. UI mobile (PWA), 6. Dokumentasi, 7. Graphify (+1 more)

### Community 49 - "Login Documentation"
Cohesion: 0.50
Nodes (4): 1. Masuk dan Keluar, Akun bawaan, Desktop, Mobile

### Community 52 - "utils.py"
Cohesion: 0.11
Nodes (11): DateRangeDialog, _as_date(), _as_datetime(), dict_get(), format_date_long(), format_time(), safe_int(), status_label() (+3 more)

### Community 53 - "ui.tsx"
Cohesion: 0.15
Nodes (24): Badge(), badgeTones, ButtonSize, buttonSizes, ButtonVariant, buttonVariants, Divider(), EmptyState() (+16 more)

### Community 54 - "Windows 7 Documentation"
Cohesion: 0.20
Nodes (10): Apotek Pahala untuk Windows 7 (64-bit), Artefak, Instalasi, Lokasi data dan troubleshooting, Menjalankan versi portabel, Penggunaan pertama, Persyaratan Windows 7, PWA mobile dari perangkat lain (+2 more)

### Community 55 - "Dashboard.tsx"
Cohesion: 0.18
Nodes (21): AXIS, BacktestChart(), ChartTooltip(), DonutChart(), ForecastChart(), MiniBars(), Sparkline(), TrendChart() (+13 more)

### Community 56 - "README and Project Overview"
Cohesion: 0.15
Nodes (13): Akun Bawaan, Apotek Pahala — Pharmacy Intelligence, Catatan Data Aktual, Dokumentasi Lanjutan, Fitur Utama, Keamanan dan Operasional, Lisensi dan Kredit, Menyiapkan Ulang Data Aktual (+5 more)

### Community 58 - "api/weather.py"
Cohesion: 0.16
Nodes (12): _bmkg_number(), _bmkg_parse_date(), create_weather(), delete_weather(), export_weather(), fetch_bmkg_banjar(), list_weather(), update_weather() (+4 more)

### Community 59 - "Architecture Documentation"
Cohesion: 0.14
Nodes (14): 10. Backup, Restore, dan Reset, 11. Keputusan Teknis Penting, 1. Gambaran Umum, 3. Skema Database, 5.1 Fitur, 5.2 Pelatihan dan evaluasi, 5.3 Prakiraan, 5.4 Pengadaan (+6 more)

### Community 77 - "schemas.py"
Cohesion: 0.15
Nodes (21): ImportCommitRequest, ImportPreviewRequest, LoginRequest, MedicineBase, MedicineCreate, MedicineOut, MedicineUpdate, ModelSettings (+13 more)

### Community 78 - "reports_service.py"
Cohesion: 0.19
Nodes (8): data_range(), export(), summary(), types(), build_report(), _default_range(), _format_rupiah(), report_dataframe()

### Community 79 - "Testing Documentation"
Cohesion: 0.18
Nodes (11): 1. Ringkasan Hasil, 2. Pengujian Backend, 3.1 Tinjauan tipografi dan ikon (22 November 2026), 3. Pengujian Desktop, 4. Pengujian Mobile, 5. Pengujian Data dan Model, 6. Regresi dan Perbaikan yang Diverifikasi, 7. Pengujian Paket Windows 7 SP1 x64 (+3 more)

### Community 80 - ".submit"
Cohesion: 0.23
Nodes (5): ok(), ok(), bad(), ok(), task()

### Community 81 - "Windows Run Guide"
Cohesion: 0.25
Nodes (8): 1. Prasyarat, 2. Pasang dependensi, 3. Jalankan backend, 4. Jalankan desktop, 5. Jalankan mobile (mode pengembangan), 6. Build mobile untuk produksi, 7. Paket native Windows 7, Menjalankan Aplikasi (Windows)

### Community 82 - "generate_framework_pdf.py"
Cohesion: 0.11
Nodes (10): bullets(), callout(), code_block(), data_table(), kpi_card(), kpi_grid(), layer_box(), p() (+2 more)

### Community 83 - "Project Documentation Index"
Cohesion: 0.20
Nodes (10): 1. Tinjauan desktop menyeluruh, 2026-11-22, 2. Keterbacaan dan tata letak, 3. Perbaikan bug, 4. Paket Windows 7, 5. Dokumentasi dan Graphify, 6. Tipografi, ikon aksi, dan QA tabel, 7. Validasi paket final (+2 more)

### Community 84 - "FormDialog"
Cohesion: 0.16
Nodes (5): ChangePasswordDialog, FormDialog, ProcurementEditDialog, StockAdjustDialog, GenerateDialog

### Community 87 - "Work Log - Apotek Pahala"
Cohesion: 0.17
Nodes (11): 0. Rebuild paket Windows 7 (source terbaru), 1. Data penjualan kasir harian (perbarui sumber utama), 2026-11-23, 2026-12-17, 2. Cleanup dead-code lanjutan, 2. Review & iterasi aplikasi (detail), 3. Rebuild paket Windows 7 & validasi, Keterbatasan (+3 more)

### Community 88 - "Weather.tsx"
Cohesion: 0.19
Nodes (14): SHELL, applyTheme(), AuthContext, AuthProvider(), AuthValue, WeatherRow, WeatherSummary, WeatherTooltip() (+6 more)

### Community 89 - "9. Pengaturan"
Cohesion: 0.50
Nodes (4): 9. Pengaturan, Desktop - tab, Mobile, Tema

### Community 90 - "Settings.tsx"
Cohesion: 0.13
Nodes (10): icons, ToastContext, ToastItem, ToastTone, ToastValue, tones, useToast(), Settings() (+2 more)

### Community 91 - "dashboard_service.py"
Cohesion: 0.23
Nodes (6): overview(), dashboard_overview(), _date_bounds(), _delta(), _period_totals(), _weekly_sales()

### Community 93 - "desktop/run.py"
Cohesion: 0.20
Nodes (4): _configure_qt5_scaling(), _install_exception_hook(), _log_path(), main()

### Community 95 - "Path"
Cohesion: 0.22
Nodes (6): find_daily_sales_zip(), _load_export(), _read_csv(), read_dbf(), resolve_weather_base(), seed_from_export()

### Community 96 - "activity.py"
Cohesion: 0.38
Nodes (5): activities(), mark_all(), mark_read(), notifications(), Notification

### Community 97 - "types.ts"
Cohesion: 0.20
Nodes (9): ActivityItem, DashboardData, Kpis, Medicine, NotificationItem, PredictionResult, StockSummary, TopMedicine (+1 more)

### Community 98 - "MedicineDialog"
Cohesion: 0.29
Nodes (4): MedicineDialog, bad(), task(), ok()

### Community 101 - "from_qdate"
Cohesion: 0.33
Nodes (4): WeatherDialog, task(), from_qdate(), today_iso()

### Community 102 - "dependencies"
Cohesion: 0.29
Nodes (7): dependencies, lucide-react@^0.548.0, react@^19.1.0, react-dom@^19.1.0, recharts@^3.2.1, react-dom, recharts

### Community 107 - "Membangun ulang paket"
Cohesion: 0.40
Nodes (5): 1. Siapkan environment build Python 3.8, 2. Build, Membangun ulang paket, Mengapa PySide2/Qt5 dan Python 3.8?, Prasyarat build

## Knowledge Gaps
- **47 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `Table` connect `Desktop UI Primitives and Pages` to `DashboardPage`, `Desktop Pages and Shared UI`, `ReportsPage`, `Desktop Widgets`, `number`, `export_service.py`, `Desktop Settings Page`, `generate_framework_pdf.py`, `ImportWizardDialog`, `Desktop Procurement Page`, `Desktop Stock Page`, `Desktop Weather Page`?**
  _High betweenness centrality (0.049) - this node is a cross-community bridge._
- **Are the 19 inferred relationships involving `SettingsPage` (e.g. with `AppShell` and `ChangePasswordDialog`) actually correct?**
  _`SettingsPage` has 19 INFERRED edges - model-reasoned connections that need verification._
- **Should `Database Models and Test Fixtures` be split into smaller, more focused modules?**
  _Cohesion score 0.09082125603864734 - nodes in this community are weakly interconnected._
- **Why does `ApiClient` connect `Desktop API Client` to `AppShell`, `Desktop Pages and Shared UI`, `api.py`, `Desktop Main Window`, `Architecture Documentation`?**
  _High betweenness centrality (0.034) - this node is a cross-community bridge._
- **Are the 17 inferred relationships involving `ThemedButton` (e.g. with `ConfirmDialog` and `DateRangeDialog`) actually correct?**
  _`ThemedButton` has 17 INFERRED edges - model-reasoned connections that need verification._
- **Should `.set_busy` be split into smaller, more focused modules?**
  _Cohesion score 0.13043478260869565 - nodes in this community are weakly interconnected._
- **Why does `SettingsPage` connect `Desktop UI Primitives and Pages` to `AppShell`, `Desktop Pages and Shared UI`, `DashboardPage`, `.ask`, `Desktop Widgets`, `.set_message`, `number`, `FormDialog`, `Desktop Prediction Page`, `ElidedLabel`, `Desktop Dashboard Page`, `.show_message`?**
  _High betweenness centrality (0.032) - this node is a cross-community bridge._