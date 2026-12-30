# Code signing policy

**Status: prepared, not applied for, nothing signed yet.** v0.1.0
was published on 2026-12-19 as **unsigned** Windows/Linux-style
release assets (see [RELEASING.md](RELEASING.md) and
`docs/RELEASE-STATUS-2026-12-19.md`);
the project is still pre-1.0 and the working title/final name remains
parked (see [RELEASING.md](RELEASING.md)). No signed binaries exist,
no application has been submitted to SignPath or to the Microsoft
Store, and this page existing does not claim otherwise. It records
the approved plan for signing from the next release onward:

1. **Windows installers (NSIS/MSI)** — free code signing for
   open-source projects via the SignPath Foundation, applied for
   after the first public release.
2. **Microsoft Store (MSIX)** — a second distribution channel,
   prepared but not submitted; Store packages are signed through
   the Store pipeline, so this channel does not depend on the
   SignPath certificate.

Once the SignPath application is approved, the project page will
carry the required attribution, worded exactly:

> Free code signing provided by SignPath.io, certificate by
> SignPath Foundation.

Until then that sentence describes the plan, not a current
arrangement, and unsigned local builds will keep triggering
SmartScreen warnings — expected, not a bug.

## Team roles

This is currently a sole-maintainer project, and the roles are
stated honestly rather than padded with invented names:

- **Author** — Nibal Sleem, the project's author and sole
  maintainer today. Writes and commits the code.
- **Reviewer** — also Nibal Sleem today, because there is no
  second maintainer yet. If contributors join, code changes
  should be reviewed by someone other than their author before
  they reach a release build; until then, release builds come
  only from the public source tree (below) so anyone can audit
  exactly what was signed.
- **Approver** — Nibal Sleem. Only the approver authorises a
  signing request in SignPath, and only for artifacts built by
  the automated release workflow from public source — never for
  a locally built binary uploaded by hand.

No company or legal entity stands behind the project today. In
particular, "NS Research" is a project/org name, **not a legally
registered company**, and nothing in the app's metadata claims
otherwise. The publisher metadata in the installers therefore
names the individual author (see below); if that ever changes,
this page and the metadata change together, before any signed
release ships under the new name.

**Action for Nibal (before applying):** enable multi-factor
authentication (MFA) on both the GitHub account that owns the
repository and the SignPath account. SignPath requires MFA for
the people who can approve signing, and the GitHub account
controls the source the signed builds come from — both are part
of the trust chain, so both need it.

## How signed builds will be produced

Release builds must be automated and verifiable from public
source — that is a SignPath eligibility requirement and good
practice regardless:

- `.github/workflows/release.yml` (prepared locally, parked like
  the other workflows — it runs nowhere until the repo is
  published and Actions is enabled by the owner) builds the
  Windows installers from the checked-out source on a GitHub
  runner, runs the test suites first, and publishes SHA-256
  hashes (`SHA256SUMS.txt`) alongside the artifacts so anyone
  can verify a download matches the build.
- The workflow's signing step is a clearly marked placeholder
  that does nothing until SignPath is configured (organisation
  and project identifiers, API token secret). Enabling it is a
  deliberate owner decision after approval, not a side effect of
  merging the workflow.
- No private signing key is stored in this repository or on a
  maintainer machine: with SignPath, signing happens in their
  service after the approver authorises the request, which is
  precisely why this route was chosen over buying a certificate
  and guarding a key file.

## Signed-binary metadata

Set consistently, with the working title kept consistent until
the final name is decided (parked for the owner — renaming after
a first signed release would break app identity, so it must be
settled before then):

- Product name: **Better OpenCode** (working title) —
  `productName` in `src-tauri/tauri.conf.json`, window title and
  bundle descriptions agree.
- Version: **0.1.0** — `version` in `src-tauri/tauri.conf.json`,
  `src-tauri/Cargo.toml` and the workspace `Cargo.toml` agree; a
  UI test pins them together so they cannot drift silently.
- Publisher / copyright: **Nibal Sleem** — `bundle.publisher` and
  `bundle.copyright` in `src-tauri/tauri.conf.json`, `authors` in
  the Cargo metadata. An individual, honestly named; no invented
  company.
- Bundle identifier: `app.betteropencode.desktop` - a
  placeholder tied to the working title in v0.1.0; changing it after
  the first public release is an identity break, so finalise it
  deliberately with any rename before the first signed release.

## Privacy position

Based on what the code actually does today (verified against the
codebase, not aspirational):

- **No telemetry, no analytics, no crash reporting, no account.**
  Nothing in the app phones home on its own. The update check is
  a stub with no endpoint configured by default, so it makes no
  network request unless the user configures one.
- **Local-first storage.** Sessions, transcripts, task lists and
  usage records live in a local SQLite database; settings in a
  local `config.json`; UI preferences (theme, locale, selected
  model id, mode) in the webview's local storage. Exports and
  backups are files the user explicitly chooses to write.
- **API keys stay with the user.** Keys entered in Settings are
  stored in the OS keyring (with a labelled in-memory fallback
  when no keyring is available — never plaintext on disk by the
  app's own doing), are never bundled with the app, and are sent
  only to the provider endpoint the user configured. A literal
  key hand-written into `config.json` is preserved as-is; the
  app neither requires nor recommends that.
- **Network traffic is user-directed.** The app contacts only:
  the model provider the user picked (prompts, attached files
  and tool results go there — that is what a coding agent is),
  MCP servers the user connected, web fetch/search when the
  agent's tools are approved to use them, and an update endpoint
  only if the user configured one. Tool calls that touch the
  filesystem, shell or network go through the permission gate.
- **Signing changes none of this.** A signature attests where a
  binary came from; it does not add collection, and the signed
  and unsigned builds are the same source.

If any of this stops being true — a telemetry feature, a hosted
service, a default update endpoint — this page must be updated
in the same change, before it ships.


Round 296 consistency: the redesign is
approved and the Windows proof route is the
parked CI workflow (`windows-build.yml`,
unsigned NSIS/MSI + exe with SHA256SUMS,
manual-only, read-only, no secrets) once the
owner approves publishing and Actions is
enabled. That changes nothing here: no
SignPath application has been submitted, the
signing step in `release.yml` remains an
`if: false` no-op, installers stay unsigned
until approval, and the working title /
placeholder identifier
(`app.betteropencode.desktop`) must still be
finalised before a signed release.
