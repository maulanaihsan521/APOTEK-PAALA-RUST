# Port `parse_qty` to Rust

`parse_qty` (`app/seed/daily_sales.py:45`) took 2% of `python -m app.seed.real_data --export-only`. Port it, and only it, in `src/port.rs` of this crate (C:\Users\lenovo\Music\CAPSTON PITON-rust\backend\rust\parse-qty-rs). The bindings, the recorded cases and `rust-anything.json` are generated: leave them as they are.

## Rules

- Match the original exactly on every recorded case in `cases.jsonl`: values, errors and their messages, edge cases (empty input, Unicode, large numbers). Read the original first; port its behavior, not a cleaner idea of it.
- No `unwrap`, `expect` or `panic!` outside tests; no `unsafe` without a `// SAFETY:` comment.
- Keep helpers private; only the unit's functions are `pub`.
         - Do not create or edit `known-diffs.jsonl`, `Cargo.toml`, `build.rs`, `src/lib.rs` or the recording: a difference accepted there is not a port, and `go` does not switch a unit on over one.
- Never hard-code recorded outputs or weaken tests; gate checks both.
- Keep the port within 3x the original's lines plus 50 (gate's `size` check). If matching the original needs more, say so instead of dropping behavior: only the user can allow more, with a `[[size]]` decision; do not write one.

## Loop

```sh
rust-anything build .
rust-anything diff .     # every recorded case must match
rust-anything gate .     # fmt, clippy, tests, unsafe, API, diff
```

Done when `diff` matches every case and `gate` passes. Do not switch the port on; `rust-anything go` does that once both pass.
