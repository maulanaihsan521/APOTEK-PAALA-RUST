# Research: UI (initial notes, 2026-12-17)
Sources: https://docs.rs/leptos , https://docs.rs/egui , https://tauri.app/
- ADR-004 (user): single Rust WASM web UI (Leptos CSR) served by the Rust binary for desktop browser + mobile; PySide desktop and React mobile become reference.
- Native egui/iced rejected for this port: 8 modules of tables/charts/forms would be rewritten with no reuse; web UI reuses the same API and responsive design.
- Windows 7: current Rust MSVC targets need Windows 10+ (ADR-007 drops Win7 packaging).
Fit: Leptos full for the decided shape; effort is the UI wave (wave 4), not a blocker for API waves.
