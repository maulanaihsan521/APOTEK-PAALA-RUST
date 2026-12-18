# rust/ui - Leptos CSR frontend (ADR-004)

Build (from this folder):
1. `rustup target add wasm32-unknown-unknown` (once)
2. `cargo install wasm-bindgen-cli --locked` (once; version must match Cargo.lock wasm-bindgen)
3. `cargo build --target wasm32-unknown-unknown --release`
4. `wasm-bindgen --target web --out-dir dist --release ../../target/wasm32-unknown-unknown/release/ui.wasm` (adjust path to this crate target dir)
5. Copy `index.html` into `dist/`.

The Rust server serves this build at `/ui/` (and `/` keeps serving the legacy mobile dist for recorded-case compatibility until cutover is approved).
