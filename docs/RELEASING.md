# Building & releasing — status and parked approvals

**Nothing here is published.** The Windows build script and the CI
workflows were prepared locally so they are ready when the owner
says go; no remote has them and no release exists. One approval
has been given: the near-black redesign (2026-12-18 11:17
Beirut), with CI — not the owner's PC — as the Windows build
proof route. Every other parked item below still needs an
explicit owner decision — do not infer one from this document
existing.

## v1 sequence (round 419 readiness audit, 2026-12-19)

Owner direction: release v1 as a proper Windows installer/portable
exe. The tree is release-ready; the remaining steps are sequenced
owner/coordinator acts, none done by this document existing:

1. **Owner decisions (before any public build):** final name +
   bundle identifier (working title "Better OpenCode",
   `app.betteropencode.desktop` — valid and shippable as-is if the
   name is kept; changing either after v1 breaks app identity);
   version stays `0.1.0` (first release) unless the owner wants a
   literal `1.0.0`; ship unsigned (SmartScreen warning, documented)
   since SignPath applies after the first public release.
2. **Publish repo + enable Actions** (owner; also enable
   private vulnerability reporting in repo Settings → Security,
   which `SECURITY.md` promises reporters), then dispatch
   "Windows build" — first green run is the Windows proof. The
   shell (9,709 lines) has never compiled on the authoring VM
   (webkit2gtk/gtk missing; no Windows target installed), so budget
   fix iterations on first CI compile; locally verified instead:
   rustfmt-clean, all 71 UI-invoked commands registered, all 171
   `boc_core` imports exist in core, `windows_subsystem` set.
3. **Smoke-test the CI artifacts** (`Better-OpenCode_0.1.0_x64-setup.exe`,
   `Better-OpenCode_0.1.0_x64_en-US.msi`,
   `Better-OpenCode_0.1.0_x64-portable.exe`, `boc_0.1.0_x64.exe`,
   `SHA256SUMS.txt` — staged by both workflows under those exact
   versioned names, derived from `tauri.conf.json`) on a Windows machine that is not the owner's
   production setup if possible: install, first-run wizard,
   provider key save, one real turn, uninstall.
4. **Create the GitHub Release manually** (workflows never do):
   attach the four staged artifacts + SHA256SUMS.txt, paste
   `docs/RELEASE-NOTES-DRAFT.md` with DRAFT header/checklist
   removed and honest-limits re-verified that day.
5. After v1: SignPath application (prepared, not applied),
   update-channel decision, docs-site hosting decision.

Round 420 de-risk: `scripts/check-shell-stub.py` type-checks and
unit-tests the shell against real `boc-core` with a stub Tauri
surface (signatures mirrored from the locked tauri 2.13.1 /
plugin-dialog 2.9.0 / plugin-notification 2.8.1); it found and
fixed three compile errors that would have failed the first
Windows build, and shell tests pass 12/12 headlessly. It does not
prove bundling, capabilities or WebView2 — the first Windows CI
run is still that proof. Publish bundle audit: secret scan clean,
`.gitignore` covers env/local DBs/caches, MIT LICENSE present,
issue/PR templates + `SECURITY.md` added; first commit will be
~99 MB (369 screenshots, 78 MB) unless screenshots are trimmed.

Round 421 artifact set: both workflows build `boc` (release)
and stage exactly `Better-OpenCode_0.1.0_x64-setup.exe`,
`Better-OpenCode_0.1.0_x64_en-US.msi`,
`Better-OpenCode_0.1.0_x64-portable.exe`, `boc_0.1.0_x64.exe`
+ `SHA256SUMS.txt` in `dist/` (names derived from
`tauri.conf.json`, workspace/Tauri version drift refused,
missing/duplicate artifact fails the run). Screenshots
losslessly re-encoded (pixel-identical, 80.76→80.30 MB;
no pngquant/oxipng/zopfli on the VM, PIL only) — first
commit still ~101 MB raw / ~80 MB packed, screenshots
dominate; trimming further means deleting referenced
shots (owner call), not compression.

Round 422 release-surface prep (still nothing published):
`scripts/smoke-windows.ps1` smoke-tests the staged `dist/`
set on a Windows CI runner or spare box — exact five files,
one version, SHA256SUMS verified, x64 app/CLI PE plus a valid
NSIS PE bootstrapper, `boc`
--version/--help-first-screen/unknown-command/completions/
`doctor --json` against a throwaway temp profile, portable
version resource when stamped, NSIS silent install to a temp
dir + launch-stays-up + silent uninstall, MSI read-only
ProductVersion + admin guidance (never installed by the
script). No network (WebView2-missing skips the install leg
unless `-AllowWebView2Download`), no key entry; PASS/FAIL/SKIP
summary, exit 1 on any FAIL. Run it as step 3 above:
`powershell -ExecutionPolicy Bypass -File scripts\smoke-windows.ps1`
(add `-SkipInstall` for the artifact/CLI legs only). It has
not run on Windows yet — first CI run is its proof too; here
it was syntax-reviewed and content-asserted in UI tests (no
pwsh on the dev VM). Hero screenshots (chat + MCP catalog
DEMO, serve real-against-fixture) now top the README and the
release-notes draft. `boc --help` opens with a quick start
instead of "(MVP)".

Version flip, if the owner picks `1.0.0`:
`python3 scripts/bump-version.py --to 1.0.0` dry-runs (30
replacements in 10 files: both Cargo.tomls, tauri.conf.json,
README/release-notes artifact names + heading, CODE-SIGNING,
DEMO `current_version` in ui/app.js, and the windows-ci /
update test assertions), lists every remaining `0.1.0`
mention it leaves alone (history/fixtures/discussion), and
writes nothing; `--apply` writes, then regenerate both
Cargo.locks and re-run cargo + UI tests per its printed
checklist. Dry-run verified and `--apply` proven on a scratch
copy round 422; the real tree stays `0.1.0`.

## Release-day runbook (round 423 — rehearsed on paper, not run)

Local state as of round 426: the repo is initialised locally
(branch `main`, no remote, nothing pushed) with the full tree
staged and audited — 960 files, ~101 MB raw (369 screenshots,
76.6 MB, dominate), no `target/`/`site/`/`dist/`/`.env`/local
DBs/secrets staged, workflows included. It is deliberately
**uncommitted**: the commit author email is the owner's choice
(personal vs `nibal@nsresearch.me`), not guessed here.

**Decision defaults if the owner says "go" but does not answer
name/version** (recommendation, not applied — silence is never
a go for publishing itself): keep the name "Better OpenCode"
and identifier `app.betteropencode.desktop`, ship version
`0.1.0` (honest first release; parity is 16 full / 28 partial,
so a literal `1.0.0` overclaims and can be earned later),
ship unsigned with the SmartScreen warning documented, repo
public under the NS Research org. Any of these can be
overridden by one word from him before step 2; name/identifier
cannot change after step 6 without breaking app identity.

Timed sequence from his go (times are planning budgets, not
promises; the first Windows compile is the long pole):

| When | Step | Who / notes |
|---|---|---|
| T+0 | Go confirmed; defaults above locked unless he overrides | Owner, one message |
| T+0–10m | Set author identity, commit the staged tree, create public repo, push `main` | Coordinator; commands below. Push triggers CI (Linux/Windows/macOS tests) — that is expected, it publishes nothing |
| T+10m | Enable Actions if the org/repo has them off; dispatch **Windows build** (`nsis,msi`) | Owner phone taps or coordinator with his approval; `release.yml` is not needed for v1 (same set, SignPath placeholder) |
| T+10–70m | First run: tests/clippy/fmt/UI, cold tauri-cli install (cached after), first-ever shell compile, bundle, stage+hash, smoke on the runner, artifact upload | Nobody touches his PC. Watch the run; a red step names its own fix |
| Fix loop | Each compile/smoke failure: read log, fix locally, re-run full local validation, commit, push, re-dispatch. Budget 30–60m per iteration, plan for up to 3; rust-cache + tauri-cli cache make later runs much shorter. Stop and report after 3 failed iterations or any failure that is not a code defect (runner/WebView2/signing) | Coordinator; no force-push, no skipping gates to go green |
| Green +~15m | Download the artifact zip; verify `SHA256SUMS.txt` against the five files; read the smoke step output (PASS/FAIL/SKIP — a SKIPped install leg is not a proven install). Optional second smoke on any spare Windows box: `powershell -ExecutionPolicy Bypass -File scripts\smoke-windows.ps1` | Coordinator; his PC stays out of it unless he offers |
| +~20m | Create the GitHub Release manually: tag `v0.1.0`, title "Better OpenCode 0.1.0", attach setup.exe + MSI + portable exe + `boc_0.1.0_x64.exe` + `SHA256SUMS.txt`, paste `docs/RELEASE-NOTES-DRAFT.md` minus DRAFT header/checklist, honest-limits re-verified that day, unsigned/SmartScreen note kept | Coordinator drafts, owner approves the exact text before it posts |
| Same day | Post-release: confirm release assets download and hashes match from the public page; watch first issues; only then start the SignPath Foundation application (prepared in `docs/CODE-SIGNING.md`, his MFA steps), and park Store/MSIX + update-channel decisions for after signing | Nothing auto-announces anywhere |

Abort/rollback: before the Release exists, aborting is just
stopping — artifacts expire (14 days) and the repo can stay
public without a release. After the Release, never replace
assets in place: ship a fixed `0.1.1` and mark the old one
pre-release/withdrawn in its notes, so hashes people already
verified stay meaningful.

Exact publish commands once the owner confirms name/version/
unsigned (coordinator-run; repo name/visibility are his call).
Round 423: `git init` + `git add -A` are already done locally
and audited, so the sequence now starts at identity + commit:

```bash
cd better-opencode
git status --short   # staged tree; confirm no target/, site/, .env
git config user.name "Nibal Sleem"
git config user.email "<owner-chosen email>"
git commit -m "Better OpenCode 0.1.0 — first release"
gh repo create <owner>/<repo> --public --source . --push
# then: GitHub repo Settings -> Actions -> enable, dispatch
# "Windows build" (nsis,msi), smoke-test artifacts, create the
# GitHub Release manually with NSIS + MSI + portable exe +
# SHA256SUMS.txt attached.
```

Repo description suggestion: "Open-source desktop coding agent
(Rust + Tauri) with one-click MCP connect — a friendlier
OpenCode." Topics: `coding-agent`, `mcp`, `rust`, `tauri`,
`opencode`, `ai-agent`, `desktop-app`.

If the owner picks version `1.0.0` instead of `0.1.0`, the
authoritative files are `Cargo.toml` (workspace version),
`src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, both
`Cargo.lock` files (regenerated by the next cargo run), README
Install filenames, `docs/RELEASE-NOTES-DRAFT.md`, and the
`tests/ui/windows-ci-build.test.mjs` version assertion; DEMO mock
`current_version` strings in `ui/app.js` should match too.
Historical round entries keep `0.1.0`.

Round 419 packaging fixes landed locally: explicit Windows bundle
config (per-user NSIS, silent WebView2 download bootstrapper,
en-US MSI), release workflow hardened to match windows-build
(clippy/fmt gates, allowlisted bundle input, portable exe hashed
and uploaded, required-artifact checks), dependency-audit script
no longer reds CI on the 3 known-unmaintained Linux-only
advisories (still fails on anything else), README Install section.

Round 424 first-compile preemption + release automation prep
(still nothing published): tauri-cli is pinned exactly
(`=2.13.1`, matching the locked tauri crate) in both workflows
and `scripts/build-windows.ps1`, with the version in the cache
key and a verify step that fails on a stale cached binary — an
unpinned `^2` could have drifted past the locked runtime's
config/bundler schema by release day. The main window's label
is explicit (`"main"`, matching capabilities + shell lookups).
Capabilities/ACL, plugin init (dialog granted, notification
Rust-only), icon containers (real ICO/ICNS), `frontendDist`
(local refs only, CSP-safe), absent `resources`/`externalBin`
(boc ships separately), and NSIS per-user + silent WebView2
download-bootstrapper config were all re-verified against the
tauri 2.13.1 config schema and pinned by UI assertions.

Release creation is now one reviewed command instead of manual
clicking (`scripts/release-github.sh`, dry-run by default,
never run with `--execute` yet). Sequence at the release step
above, after the smoke step is green on the exact files:

```bash
# 1. Tag the exact commit the artifacts were built from, push it
#    (--verify-tag below refuses to invent a tag):
git tag v0.1.0 && git push origin v0.1.0
# 2. Dry-run: verifies exactly 5 assets in dist/ + SHA256SUMS,
#    generates notes from RELEASE-NOTES-DRAFT.md (DRAFT header
#    and pre-ship checklist stripped, hero screenshots swapped
#    to raw.githubusercontent.com URLs, doc links absolutised;
#    refuses if any DRAFT/placeholder marker survives), prints
#    the exact gh command. Owner reads the notes file here.
scripts/release-github.sh --repo <owner>/<repo> --dist dist
# 3. Only on the owner's go:
scripts/release-github.sh --repo <owner>/<repo> --dist dist --execute
#    = gh release create v0.1.0 <5 assets> --repo <owner>/<repo>
#      --title "Better OpenCode 0.1.0" --notes-file <generated>
#      --verify-tag
```

The script refuses if a release for the tag already exists —
assets are never replaced (no `--clobber` anywhere); a bad
release is fixed by a new patch version, per the rollback rule
above. Round 424 rehearsal on a scratch copy: `--apply 1.0.0`
plus a simulated rename (productName/identifier/title) —
the rehearsal found and fixed three bump-version misses
(update-slash prose assertions, release-smoke version assert;
now 33 replacements in 11 files), after which the relevant UI
tests pass at 1.0.0; the rename flows through workflow staging,
smoke patterns and release-github slug derivation untouched,
leaving only the two intentional productName assertions and
prose (README/notes/RELEASING) as manual rename edits. Real
tree untouched: still "Better OpenCode" / 0.1.0.

Round 426 final pre-publish sweep + installer UX (still nothing
published): user-facing markers swept — remaining
"undecided"/"placeholder"/"draft" wording is deliberate (working
title, placeholder identifier, draft release notes, SignPath
no-op) and flips only with the owner's name/go decisions;
`todo`/`placeholder` hits elsewhere are the todo tool and input
placeholders, historical round counts are history, and the only
broken-link hits are literal `[text](url)` examples. Installer
config defects fixed: NSIS uninstaller icon set (was the NSIS
default), branded near-black welcome/finish sidebar
(`icons/nsis-sidebar.bmp`, 164×314) and inner-page header
(`icons/nsis-header.bmp`, 150×57) instead of stock NSIS bitmaps,
and the MSI `upgradeCode` pinned explicitly
(`566c9590-f16e-5484-9aee-e0cfcadb3083` — byte-identical to
Tauri's default UUIDv5 derivation from the current product name,
so nothing changes today, but a later rename can no longer
silently change MSI upgrade identity; never change it once an
MSI ships). Shortcut names, Start-menu placement (root, no
folder — single app) and the uninstall display name all derive
from `productName` in Tauri's stock templates; welcome/finish
page text is likewise stock MUI wording naming the product —
forking the NSIS template for custom text was deliberately not
done before the first CI build proves the stock one. The
portable exe's icon + version resource need no extra config:
tauri-build stamps `icon.ico`, FileVersion/ProductVersion from
`version`, ProductName/FileDescription from `productName`,
CompanyName from `publisher` and LegalCopyright from
`copyright` (verified in the locked tauri-build 2.8.1 source);
the smoke script reads the stamped version back on Windows.
A dated status snapshot for the owner is at
`docs/RELEASE-STATUS-2026-12-19.md` (not part of the docs site).

## First-CI compile-fix triage playbook (round 427 — prepared, not run)

The Windows shell has never compiled, so the first dispatched
"Windows build" run is expected to be a diagnostic, not a
formality. This playbook makes each fix iteration start from
evidence. Nothing here has run yet; step names below are the
exact names in `.github/workflows/windows-build.yml` (and
`release.yml`, which mirrors it).

### Where the evidence lives (check in this order)

1. **Run page**: repo → Actions → the run → the red step. The
   step log expands inline; the first `error`/`throw` line —
   not the last — is usually the cause. Search the log for
   `error[`, `error:`, `panicked at`, `throw`, `FAIL`.
2. **Full log archive**: run page → top-right `...` menu →
   "Download log archive" (one text file per step). Use this
   when the inline log truncates or for offline diffing
   between attempts.
3. **Failure-diagnostics artifact** (round 427, `if: failure()`
   in all three workflows): run page → Artifacts →
   `better-opencode-windows-failure-diagnostics` (release:
   `better-opencode-release-failure-diagnostics`; CI:
   `ci-failure-diagnostics-<os>` / `ci-ui-failure-diagnostics`).
   Contains `versions.txt` (rustc/cargo/node/tauri-cli, SHA,
   attempt), copies of `tauri.conf.json` / capabilities /
   Cargo.tomls as the runner saw them, and listings of
   `dist/`, `src-tauri/target/release[/bundle[/nsis|/msi]]`,
   `target/release` — "absent:" lines prove how far the build
   got. No secrets, no user data; best-effort (a missing tool
   shows in `versions.txt`, it does not mask the real failure).
4. **Staged-artifact zip** (`better-opencode-windows-unsigned`,
   uploaded even when smoke fails, if staging produced
   `SHA256SUMS.txt`): the exact failing installer set.
5. **Caches**: rust-cache (`shared-key: windows`,
   `cache-on-failure: true`), tauri-cli binary and bundler
   tools are saved even on failure, so iteration 2+ should be
   far shorter than the cold first run. A cache that poisons
   a run is fixed by bumping the `-1` suffix in its key —
   never by weakening a gate.

Fix-loop rules (unchanged): fix locally, re-run the full local
validation (cargo test/clippy/fmt, UI tests, DEMO, docs,
audit, stub-shell), commit, push, re-dispatch. Budget 30–60m
per iteration, plan up to 3; stop and report after 3 failed
iterations or any non-code failure. No force-push, no
`continue-on-error`, no skipping a red gate to go green.

### Failure classes: symptom → likely cause → fix route

| Red step | Symptom in log | Fix route |
|---|---|---|
| Test workspace / Clippy / Format / UI tests | Same failure reproducible locally (Windows-only test failure: path separators, line endings, file locking) | Reproduce locally first; Windows-only: fix the test/code for `\\` vs `/`, CRLF, or locked temp files — do not `#[cfg]`-skip without naming why in the commit |
| Install/Verify Tauri CLI | `cargo install tauri-cli` network/compile error, or "tauri-cli is not 2.13.1 (stale cache?)" | Transient registry failure: re-dispatch once. Stale cache: bump the cache-key suffix in both workflows together; never unpin `=2.13.1` to make it pass |
| Build bundle — tauri macro/context | `generate_context!` panic, "failed to parse" `tauri.conf.json`, icon/frontendDist errors at compile time | Config/schema drift vs locked tauri 2.13.1: fix `src-tauri/tauri.conf.json` / icons / `frontendDist` paths; re-verify with the stub harness + UI config assertions locally. The macro reads config at compile time, so a config typo is a compile error, not a runtime one |
| Build bundle — capability/ACL | "permission ... not found", capability file parse error, command "not allowed" / ACL denial at bundle or first launch | `src-tauri/capabilities/default.json` vs the plugins/commands in `src-tauri/src/main.rs`: grant exactly the missing permission (dialog only today; notification stays Rust-only), window label stays `main`. Never grant `core:default`-plus-everything to silence it |
| Build bundle — Rust compile (shell) | `error[E...]` in `src-tauri/src/main.rs` (the 9,709-line shell's first real compile) | Fix the type/API drift against locked tauri/plugin versions; mirror the fix in `scripts/check-shell-stub.py` signatures if the stub was wrong, so the stub keeps catching this class locally. Stub-green ≠ shell-green — this step is the proof |
| Build bundle — MSVC link | `link.exe` errors: LNK2001/LNK2019 unresolved externals, LNK1104 cannot open file, missing `.lib` (WebView2Loader, windows crates) | Unresolved symbol: a `windows`-crate feature or plugin native dep is missing — add the feature/dep in `src-tauri/Cargo.toml`, regenerate `src-tauri/Cargo.lock`. LNK1104/locked file: usually transient or antivirus on the runner — re-dispatch once before changing code. Wrong-arch lib: confirm `x86_64-pc-windows-msvc` target in the toolchain step |
| Build bundle — bundler download | tauri-bundler fails fetching WiX/NSIS tools into `%LOCALAPPDATA%\\tauri` (network, 403, checksum) | Non-code failure: re-dispatch (bundler-tools cache makes later runs independent of the download). Persistent 403/checksum: bump bundler-tools cache key; do not vendor tools into the repo or disable checksum verification |
| Build bundle — NSIS | `makensis` error: bitmap format/size, icon, language file, `currentUser` install-mode script error | Branded bitmaps must stay BMP 164×314 (sidebar) / 150×57 (header), icons real ICO; languages stay `["English"]` (installer is English-only by design — the app chrome is EN/AR). Fix the asset/config, not by dropping branding silently; note any dropped asset in the commit |
| Build bundle — WiX/MSI | `candle`/`light` error: upgradeCode, language `en-US`, ICE validation, duplicate component GUIDs | `wix.language` stays `en-US`; `upgradeCode` `566c9590-f16e-5484-9aee-e0cfcadb3083` must never change once an MSI ships (changing it pre-first-release still needs an owner decision). ICE errors: fix the config causing them; do not suppress ICE validation wholesale |
| Build boc CLI | `cargo build --release -p boc-cli` fails after bundle succeeded | Same fix route as workspace compile errors; the desktop bundle being green does not excuse shipping without `boc` — staging rightly refuses |
| Stage + hash | "was not built (found 0/2)", version drift, staged-count mismatch | A bundle target silently produced nothing or two files matched: read the diagnostics bundle listing for `bundle/nsis|msi` to see actual filenames, fix staging patterns/config. Version drift: workspace vs tauri version — bump via `scripts/bump-version.py`, never hand-edit one side |
| Smoke staged artifacts | `smoke-windows.ps1` FAIL lines, pwsh parse error, NSIS silent-install/launch/uninstall failure, WebView2-missing SKIP | Parse error: fix pwsh syntax (it has never run on Windows; keep 5.1-compatible syntax). FAIL leg: the named leg is the defect (hash/PE/CLI/install) — fix that, re-dispatch; a SKIPped install leg is not a proven install and must be reported as skipped. The staged zip is uploaded despite smoke failure for inspection |
| Upload steps | Artifact upload error, name collision | Transient: re-dispatch. Never rename artifacts to dodge a collision without updating staging + smoke + release script together |

Escalation: if the same class fails twice with different
symptoms, or a fix requires changing name/identifier/version/
upgradeCode/signing, stop and ask the owner — those are
identity decisions, not compile fixes.

## Build locally (works today, no approval needed)

Windows, from the repo root:

```powershell
scripts\build-windows.bat -InstallTauriCli   # first time only
scripts\build-windows.bat                    # tests + NSIS/MSI bundle
scripts\build-windows.bat -Dev               # cargo tauri dev
```

`scripts/build-windows.ps1` checks its prerequisites (Rust MSVC
toolchain, C++ Build Tools, WebView2, tauri-cli v2) with install
hints, runs the headless test suite, then `cargo tauri build`.
The installers land in `src-tauri/target/release/bundle/` and are
**unsigned** — SmartScreen will warn on first run. That is
expected, not a bug, until signing exists (below).

Linux/macOS equivalents are in the README's Build section; the
headless core/CLI test anywhere with `cargo test --workspace`.

## CI workflows (prepared, parked)

- `.github/workflows/ci.yml` — `cargo test --workspace` on
  Linux/Windows/macOS + UI syntax check. Read-only token,
  publishes nothing.
- `.github/workflows/windows-build.yml` — manual-only
  (`workflow_dispatch`), the CI Windows proof (round 296):
  cargo test + clippy + fmt (incl. shell rustfmt) + UI tests
  first, then `cargo tauri build` for allowlisted NSIS/MSI
  targets, SHA256SUMS over installers + bare exe, 14-day
  artifact upload. Read-only token, no secrets. Creates no
  GitHub Release and signs nothing. Prepared, not proven:
  the first green run after the publish go is the proof.
- `.github/workflows/release.yml` — manual-only release build
  prepared for SignPath eligibility (round 120; hardened round
  419 to the windows-build gates): tests/clippy/fmt first, builds
  NSIS/MSI + portable exe from the checked-out source, emits
  `SHA256SUMS.txt` hashes beside them, and carries a clearly
  marked SignPath signing step that is a no-op placeholder
  (`if: false`) until the application is approved and the owner
  configures it. Creates no GitHub Release and publishes
  nothing.

All three files carry a PARKED header. They run nowhere until the
repo is published and Actions is enabled — **parked approval
#1: publish the repository (and decide its name/visibility)**.

## Auto-update (check-only stub)

Settings → Updates and `boc update check` run a version *check*
only (core `update` module):

- **No endpoint is configured by default** — there is no release
  channel — so a check reports `not_configured` and makes no
  network request. It never claims the app is up to date.
- Setting `BOC_UPDATE_URL` or `"update_url"` in `config.json`
  to an HTTPS manifest you host (`{"version": "…", "notes": "…",
  "url": "…"}`) enables the comparison. Plain HTTP is accepted
  only for localhost testing.
- **Download/install is not implemented**: no signing keypair,
  no signed artifacts, no hosted manifest, `can_install` is
  always `false`. The Tauri updater plugin is deliberately not
  wired in yet.

## Parked approvals checklist

In dependency order; each is the owner's call:

1. **Publish the repo** (name, visibility, org), enable
   Actions and private vulnerability reporting (Settings →
   Security; `SECURITY.md` depends on it), then dispatch
   "Windows build" once — three
   phone-first steps, in that order; the first green run is
   the Windows proof (the owner does not run it on his PC).
2. **Final app name + bundle identifier.** The identifier
   (`app.betteropencode.desktop` in `src-tauri/tauri.conf.json`)
   is a placeholder; changing it after a first release breaks
   app identity (updates, per-app data, keyring entries), so it
   must be settled *before* any public build.
3. **Windows code signing — route approved, application
   parked.** Free code signing via the SignPath Foundation for
   the NSIS/MSI installers, applied for after the first public
   release, with Microsoft Store (MSIX) as a second channel
   (prepared, not submitted). The policy page
   ([CODE-SIGNING.md](CODE-SIGNING.md)) states the roles
   (author/reviewer/approver — sole maintainer today, Nibal as
   approver), the privacy position, the consistent binary
   metadata, and the MFA action for the owner (GitHub +
   SignPath accounts). No application has been submitted and no
   signed binaries exist; until approval every installer is
   unsigned and SmartScreen warns.
4. **Update channel**: hosting for signed artifacts + manifest,
   an updater signing keypair (public key pinned in the app),
   and wiring the Tauri updater plugin to replace the stub.
5. **First release**: version bump, release notes (draft prepared
   at `docs/RELEASE-NOTES-DRAFT.md`, round 18 — unpublished, with
   its own pre-ship checklist), and actually creating a GitHub
   Release (the workflows above deliberately never do this).
6. **Publish the docs site**: `scripts/build-docs-site.py`
   generates a static site into `site/` (gitignored) from the repo
   Markdown; hosting it anywhere public is its own approval, and
   the landing page's honest-status wording must still be true on
   the day it goes live.

Until 1–6 happen, the honest status is: builds are local and
unsigned, CI is prepared but inert, and updates are check-only
against an endpoint nobody has configured.
