# Release status — 2026-12-19 (draft for the 16:04 report; numbers frozen round 427)

**Update (2026-12-19, later that day): v0.1.0 is published** —
the repo is public and the release (unsigned setup EXE/MSI/
portable/`boc` CLI + `SHA256SUMS.txt`, built by Windows CI) is
live. The snapshot below is the pre-release go/no-go record, kept
as history: its decisions table and go sequence are superseded by
the release having happened, and counts are frozen at round 427.
Detail and the full runbook: `docs/RELEASING.md`.

## Done / proven (on the dev VM, this tree)

- Feature parity vs OpenCode: **16 present / 28 partial /
  0 missing** of 44 (`docs/PARITY.md` is the honest scoreboard;
  partial means a real subset works, gaps named there).
- Tests green (re-run and re-counted round 427, not carried
  forward): Cargo **1143** (254 CLI + 884 core + 5 E2E; 3 LSP +
  1 doc ignored), UI **1864/1864**, DEMO **3574** checks, docs
  site **14 pages**, dependency audit clean (0 vulns in 789
  checked packages across both lockfiles; 3 known-unmaintained
  Linux-only crates, warned per lockfile), clippy/fmt clean
  (workspace + shell rustfmt), shell type-checked + unit-tested
  headlessly against real core via the stub harness (12/12).
- Clean-archive rehearsal passed: the staged tree (960 files,
  ~101 MB, screenshots dominate) builds/tests from a fresh
  extraction; secret scan clean; no `target/`/`site/`/`.env`/
  local DBs staged.
- Release machinery prepared and rehearsed on paper/scratch:
  pinned tauri-cli `=2.13.1`, both Windows workflows stage
  exactly 5 files (`Better-OpenCode_0.1.0_x64-setup.exe`,
  `Better-OpenCode_0.1.0_x64_en-US.msi`,
  `Better-OpenCode_0.1.0_x64-portable.exe`, `boc_0.1.0_x64.exe`,
  `SHA256SUMS.txt`), Windows smoke script, one-command release
  script (dry-run default, refuses to replace assets),
  version-flip script (dry-run; `--apply` proven on scratch).
- Installer UX finished in config: per-user NSIS (no admin),
  silent WebView2 bootstrapper if missing, branded near-black
  welcome/finish + header bitmaps, matching uninstaller icon,
  en-US MSI with the upgrade code pinned (rename-stable, must
  never change after an MSI ships). Portable exe gets icon +
  version resource stamped from config by tauri-build.
  Installers are English-only (NSIS `English`, MSI `en-US`, no
  language selector) — stated in README Install + release
  notes; the app chrome is English/Arabic RTL. Settings →
  Keyboard shortcuts audited against the key handler round
  427: Alt+Shift+arrows child-session navigation and F3
  find-stepping were implemented but undocumented, now listed.
- Compile-fix loop ready (round 427): `docs/RELEASING.md`
  triage playbook (exact log/artifact locations; symptom →
  fix-route table for tauri macro/capability, shell compile,
  MSVC link, bundler download, NSIS, WiX/MSI, staging, smoke
  pwsh), and all three workflows upload a failure-diagnostics
  bundle on any failure (versions, config/capability copies,
  listings; no secrets) beside the staged-artifact upload that
  already survives a smoke failure.
- Experiential Labs preset exact and untouched (free DeepSeek
  abliterated identity, low/high/max only, no
  `parallel_tool_calls`, no key bundled — bring your own key;
  free tiers are the providers' promos and can end).

## Packaged-ready (prepared, awaiting only the go)

- Repo tree staged and audited locally (since published; see the
  update at the top).
- Workflows complete and live: CI (Linux/Windows/macOS tests),
  Windows build (manual dispatch, read-only token, no secrets),
  release build with SignPath placeholder (`if: false`).
- Release notes drafted (`docs/RELEASE-NOTES-DRAFT.md`) with
  honest limits; the release script strips the DRAFT header/
  checklist and refuses if any placeholder marker survives.

## Unproven (honest limits)

- **The Windows shell had never compiled at snapshot time.** It
  was stub-checked headlessly; bundling, capabilities/ACL,
  WebView2, NSIS/MSI generation and the smoke script were proven
  afterwards by the Windows CI runs that produced v0.1.0 — that
  CI route, not the owner's PC, remains the proof.
- Builds will be **unsigned**: SmartScreen warns on first run
  ("More info" → "Run anyway"). SignPath free signing applies
  only after the first public release; Store/MSIX is a later
  second channel. Nothing has been applied for.
- Updates are check-only (no endpoint configured, never
  self-installs). Docs site is generated locally, not hosted.
- 28 of 44 parity rows are partial — v1 is a first release, not
  full OpenCode parity, and `0.1.0` says so honestly.

## Decisions needed from the owner

Defaults apply if he says "go" without answering; any can be
overridden by one word before publishing. Name/identifier cannot
change after the release without breaking app identity.

| Decision | Default |
|---|---|
| Publish at all | Only on explicit go — silence = no |
| Name / identifier | Keep "Better OpenCode" / `app.betteropencode.desktop` |
| Version | `0.1.0` (not `1.0.0`; parity doesn't earn it yet) |
| Signing | Ship unsigned, SmartScreen note documented |
| Repo | Public, under the NS Research org |
| Commit author email | Owner picks (personal vs `nibal@nsresearch.me`) |

## Exact go sequence (from his go; budgets, not promises)

1. **T+0–10m** — Lock defaults/overrides, set author identity,
   commit the staged tree, create the public repo, push `main`
   (push triggers CI tests only; publishes no release). Enable
   Actions if off + private vulnerability reporting.
2. **T+10m** — Dispatch "Windows build" (`nsis,msi`).
3. **T+10–70m** — First run: tests/clippy/fmt/UI, cold
   tauri-cli install, first-ever shell compile, bundle,
   stage+hash, smoke on the runner, artifact upload.
4. **Fix loop** — Per failure: read log, fix locally, full local
   validation, commit, push, re-dispatch. Budget 30–60m per
   iteration, plan up to 3; stop and report after 3 failed
   iterations or any non-code failure (runner/WebView2/signing).
   No force-push, no skipping gates.
5. **Green +~15m** — Download artifacts, verify `SHA256SUMS.txt`,
   read smoke PASS/FAIL/SKIP (a skipped install leg is not a
   proven install).
6. **+~20m** — Tag `v0.1.0`, dry-run `scripts/release-github.sh`,
   owner approves the exact notes text, then `--execute`
   creates the GitHub Release with the 5 assets.
7. **Same day** — Verify public downloads/hashes, watch first
   issues; only then start the SignPath application (owner MFA
   steps). Abort before step 6 = just stop; after it, fix
   forward with `0.1.1`, never replace assets.

Total if first CI run is green: roughly **1.5–2 hours** from go
to published release. With fix iterations: add 30–60m each.
