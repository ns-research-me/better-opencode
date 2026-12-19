## What

## Why

## Checks run
- [ ] `cargo test --workspace`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo fmt --all -- --check` (+ `rustfmt --edition 2021 --check src-tauri/src/main.rs` if the shell changed)
- [ ] `node --test "tests/ui/*.test.mjs"` (if UI changed)

No secrets, keys or private paths in the diff. DEMO/simulated/stub
behaviour stays honestly labelled (see CONTRIBUTING.md).
