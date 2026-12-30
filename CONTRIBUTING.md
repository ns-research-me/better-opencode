# Contributing

Better OpenCode is a pre-1.0 project under active construction;
**v0.1.0 is released** (unsigned installers, check-only updates - see
`docs/RELEASING.md` and `docs/RELEASE-STATUS-2026-12-19.md`). The
headless core/CLI build and test on Windows/Linux/macOS; the Tauri
desktop shell is compiled and bundled in Windows CI, so a real desktop
build report or platform fix is always valuable.

## Build and test (headless, works anywhere)

```
cargo test                          # core + CLI unit/integration tests
node --test "tests/ui/*.test.mjs"   # UI dictionaries/contrast/etc.
node scripts/check-ui.mjs           # headless-Chromium DEMO smoke check
python3 scripts/build-docs-site.py --check   # docs site + link check
python3 scripts/audit-deps.py       # OSV/RustSec check of both lockfiles
```

Open `ui/index.html` in a browser for the clearly-labelled DEMO
mode (mock data, no backend).

## Desktop shell

`src-tauri/` is a standalone crate, excluded from the workspace so
the core builds without GUI libraries. On a machine with the Tauri
prerequisites, `cargo tauri dev` / `scripts/build-windows.ps1`
build it. Expect small fix-ups on the first real build — report
them with the exact compiler output.

## Ground rules

- **Honest labelling.** DEMO/simulated/stub behaviour must say so
  in the UI and the README. Never present a stand-in as the real
  path (catalog vs live, simulated vs hardware, tested vs
  untested).
- **Secrets** go to the OS keyring only — never config files,
  browser storage, logs, or `Debug` output.
- **Permissions:** new tools default to "ask". A tool may declare
  itself read-only only if it cannot mutate anything; plan mode
  and subagents trust that declaration.
- **Untrusted bytes** (provider, MCP, LSP, web) get size caps and
  timeouts. See `docs/SECURITY-AUDIT.md` for the current limits.
- **Dependencies:** compatible updates applied + re-tested in the
  same change; major bumps one crate at a time with its changelog
  read. See `docs/DEPENDENCIES.md`.
- Tests accompany behaviour changes; `cargo fmt` and
  `cargo clippy` clean.

## Parked (needs the maintainer's approval first)

Publishing anything: the repo, releases/installers, the docs site,
CI activation, the final app name and bundle identifier
(`app.betteropencode.desktop` is a placeholder — changing it after
a first release breaks app identity). See `docs/RELEASING.md`.
