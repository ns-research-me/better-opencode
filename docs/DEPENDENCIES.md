# Dependencies & audit — round 19 (2026-12-17)

Two lockfiles: the workspace (`Cargo.lock`, core + CLI) and the
standalone Tauri shell (`src-tauri/Cargo.lock`). Both are checked;
the shell lockfile matters even though the shell has not compiled on
the dev VM yet.

## Audit re-run round 419 (2026-12-19)

`python3 scripts/audit-deps.py` against both lockfiles: 789
registry packages, **0 known vulnerabilities**, 6
known-unmaintained warnings (the 3 zbus-stack advisories below in
each lockfile). The script previously counted those unmaintained
advisories as vulnerabilities and exited 1, which would have made
the prepared CI audit step red on first push; it now reports them
as WARN (explicit allowlist with rationale in the script) and
still fails on any other advisory or if it cannot check.

## Added round 372 (2026-12-19): crossterm 0.29

`boc tui` needs raw mode, alternate screen and key/resize/mouse/
paste events on Unix + Windows; hand-rolling termios + Win32
console mode blind (the Windows side uncompiled here) was the
riskier option. `crossterm` 0.29.0 (mature, MIT) was fetched from
crates.io this round — it was not previously in the lockfile or
local cache — and added to `crates/cli` only, default features
minus `derive-more` (`bracketed-paste`, `events`, `windows`). No
ratatui: the TUI state machine and frame renderer are ours. Its
transitive additions (signal-hook/-mio, rustix, parking_lot,
winapi/crossterm_winapi on Windows) ride the workspace lockfile;
re-run `cargo audit` / `scripts/audit-deps.py` with the next
dependency pass — no new advisory was checked this round, and
that limit is stated rather than implied clean.

## Vulnerability check — run 2026-12-17, one real finding, fixed

`cargo audit` 0.23.0 (installed locally this round; RustSec advisory
DB, 1,654 advisories loaded) against both lockfiles:

- **Found:** `libsqlite3-sys` 0.30.1 (via `rusqlite` 0.32) —
  RUSTSEC-2026-0459 / CVE-2026-119375, medium (6.8), in the bundled
  C SQLite. Fixed by upgrading `rusqlite` 0.32 → **0.44**
  (`libsqlite3-sys` 0.41.0) in `crates/core/Cargo.toml` and both
  lockfiles. No code changes were needed; the full test suite
  passes on the new version.
- **After the fix: 0 vulnerabilities** in both lockfiles
  (workspace: 292 crate dependencies scanned; shell: 531).
- **Unmaintained warnings, 6 → 3.** The first run also flagged
  `chrono` (RUSTSEC-2026-0543), `serial` (RUSTSEC-2017-0008) and
  `pin-utils` (RUSTSEC-2026-0441). All three are gone now:
  `chrono` was replaced by a small std-only UTC helper
  (`crates/core/src/time.rs`, tested against known timestamps —
  the app only needed epoch millis + date formatting), and
  `portable-pty` 0.8 → **0.9** dropped `serial`/`pin-utils`.
  Remaining: `zbus_names`, `zvariant`, `zvariant_derive`
  (RUSTSEC-2026-0370/0371/0372, unmaintained, no fixed upgrade) —
  transitive via `keyring` → Secret Service on Linux only; they
  move when that stack does.
- **Honest limit:** the yanked-crate check could not complete on
  this VM (registry requests timed out per package), so the
  confirming runs used `--no-yanked`. Vulnerability status is
  verified; yanked status is not. Re-run plain `cargo audit` in
  CI (prepared, parked) where the registry is reachable.

Reproduce:

```
cargo audit                 # workspace
cargo audit --file src-tauri/Cargo.lock
python3 scripts/audit-deps.py   # no-install OSV/RustSec fallback;
                                # exits non-zero if it cannot check
```

## Update check (2026-12-17, `cargo update --dry-run --verbose`)

Applied this round, each re-tested with the full suite:

- `toml_edit` 0.25.21 → 0.25.22 (patch, transitive, both lockfiles)
- `rusqlite` 0.32 → 0.44 (the CVE fix above)
- `portable-pty` 0.8 → 0.9 (dropped the unmaintained `serial` stack)
- `chrono` removed entirely (std-only `time` module instead)

Everything else is already at the highest version its semver range
allows. One direct dependency still has a newer **major** version
available and is deliberately **not** upgraded blind — it needs
its own compile + test pass (and, for shell-only paths, a machine
that can build the shell). The other five from the original list
were applied in round 19 (below):

| Crate | Pinned | Latest | Used for | Why parked |
| --- | --- | --- | --- | --- |
| `reqwest` | 0.12 | 0.13 | provider + OAuth HTTP | 0.13 `rustls` = aws-lc (C build) + platform verifier, not ring; deliberate TLS decision, see round 18/19 below |

Transitive-only, behind latest: `target-lexicon` 0.13.5 (0.13.6,
shell lockfile only). It moves when its parent does. (The lagging
`generic-array` 0.14.7 left the graph with the round-19 `sha2`
bump.)

## Major-bump evaluation — round 18 (2026-12-17, copy only, not applied)

All six parked majors were bumped **together in a throwaway copy**
of the workspace (branch-like; the real `Cargo.toml`/lockfiles are
unchanged) and the full suite ran there: **262 passed, 3 ignored,
plus the new E2E mock-provider tests (2 passed)** — with **zero
code changes**. The only edit needed was one feature rename:

- `reqwest` 0.12 → 0.13.5: `rustls-tls-native-roots` no longer
  exists. The replacement is plain `rustls`, but its meaning
  changed: 0.12 meant ring + native roots; 0.13 means
  **aws-lc-rs** (a C library, built via `aws-lc-sys` + cmake)
  plus `rustls-platform-verifier` for roots. It compiles and
  passes here, but it adds a C build to every platform — on
  Windows that means extra native build tooling in the release
  path — and swaps the TLS crypto provider. `rustls-no-provider`
  exists if we want to supply ring ourselves. **Recommendation:
  park reqwest until the Windows shell build is proven, then
  decide aws-lc vs ring explicitly; do not take it as a drive-by.**
- `dirs` 5 → 7.0.0: `config_dir()` semantics unchanged on the
  paths we use (XDG / Known Folder / Standard Directories).
  Also pinned in `src-tauri/Cargo.toml` — bump both together.
- `base64` 0.22 → 0.23.1: API unchanged for our `Engine` use,
  but 0.23 adds a **default-on `simd-unsafe` feature**. If we
  bump, use `default-features = false, features = ["std"]` to
  keep the scalar engine on OAuth/image paths.
- `getrandom` 0.3 → 0.4.4: `fill()` call site unchanged.
- `sha2` 0.10 → 0.11.3: `Digest`/`Sha256` PKCE path unchanged
  (note: 0.11.2 was yanked; the lockfile must land on ≥0.11.3).
- `similar` 2.7 → 3.3.0: diff API unchanged; 3.x adds opt-in
  indent-heuristic/anchored diffs (off by default), so rendered
  hunks should not shift — the diff tests pass unchanged.

Lockfile size in the copy: 292 → 288 packages (aws-lc/cmake/jni
stack in, ring-era crypto stack partly out). Verdict: the five
non-reqwest bumps are safe to apply one at a time per the rule
below (base64 with the feature trim); reqwest is a deliberate
TLS-provider decision, parked. Nothing was applied this round —
evaluation only, per the one-at-a-time rule.

## Major bumps applied — round 19 (2026-12-17)

The five non-reqwest bumps from the round-18 evaluation were
applied to the real workspace **one at a time, full suite
(262 unit + 2 E2E, 3 ignored) after each, all green, zero code
changes**:

1. `dirs` 5.0.1 → **7.0.0** (core + `src-tauri` together;
   deduplicated in both lockfiles, old windows-sys stack out).
2. `base64` 0.22.1 → **0.23.1**, declared
   `default-features = false, features = ["std"]`.
   **Correction to round 18:** the trim does not keep
   `simd-unsafe` out of the final build — feature unification
   means `hyper-util` (via reqwest) enables `default` →
   `simd-unsafe` on the same crate instance, and already did
   before the bump (hyper-util was on base64 0.23.1 while our
   direct copy was 0.22.1). Our OAuth/image paths stay scalar
   because they use the `GeneralPurpose` engines (`STANDARD`,
   `URL_SAFE_NO_PAD`), not the new SIMD engines; no new unsafe
   code entered the binary.
3. `getrandom` 0.3.4 → **0.4.4** (`fill()` unchanged; wasi stack
   dropped from the workspace lockfile).
4. `sha2` 0.10.9 → **0.11.3** (not the yanked 0.11.2; old
   digest/crypto-common/generic-array stack out).
5. `similar` 2.7.0 → **3.3.0** (diff output unchanged; adds
   transitive `bstr`).

`reqwest` stays at **0.12.28** in both manifests — the aws-lc vs
ring decision is parked until the Windows shell build is proven.
It is now the only direct dependency behind latest
(`cargo update --dry-run --verbose`: "Unchanged reqwest v0.12.28
(available: v0.13.5)", nothing else).

Lockfiles: workspace 292 → **273** packages, shell 531 → **514**
(deduplication). Final verification: suite green, clippy clean
(`--workspace --all-targets`), `cargo audit --no-yanked` **0
vulnerabilities** in both lockfiles (273 + 514 scanned), same 3
unmaintained `zbus`-stack warnings as round 17; yanked check
still unverified on this VM (registry timeouts), as before.

Rule going forward: compatible patch/minor updates get applied and
re-tested in the same round they are found; a vulnerability or
unmaintained flag on a direct dependency gets fixed in that round
too (upgrade, replace, or remove — as above), not parked; other
major bumps go one crate at a time with the full test suite and
that crate's changelog read for behaviour changes in paths this
app relies on (SQLite, TLS, keyring, PTY).
