# Security policy

## Reporting a vulnerability

Please do not open a public issue for a vulnerability. Use GitHub's private
vulnerability reporting on this repository (Security tab -> "Report a
vulnerability") so the report stays private until a fix is ready. Include the
version/commit, platform, reproduction steps, and whether a tool approval
prompt was involved. API keys must be redacted from reports, logs and
screenshots before sharing anything.

## Supported versions

| Version | Supported |
| --- | --- |
| `0.1.x` | yes (current pre-1.0 line) |
| older / untagged builds | no |

`0.1.0` is an early release: installers are unsigned until code signing is
set up (see `docs/CODE-SIGNING.md`), and updates are check-only. Release
artifacts built by the manual release workflow carry SHA-256 hashes and, when
the workflow is run, SLSA build-provenance attestations (`gh attestation
verify <asset> --repo <owner>/<repo>`).

## Security model (what is enforced)

- **Approval gate.** Built-in tools default to `ask`; `write`, `edit`,
  `bash`, web tools, LSP, MCP and custom tools require approval unless a
  persisted rule allows them. Plan mode exposes only read-only tools. A
  project config / project agent may only *tighten* permissions; only
  trusted user/global layers may loosen them. `deny` still refuses under
  `--yes`.
- **Consent display.** Desktop approval prompts show the tool detail with
  both the head and tail preserved when long, visibly escape bidi/control
  characters, focus **Deny**, and cannot be dismissed with Esc. CLI prompts
  state that "always" applies to all future calls of that tool.
- **File sandbox.** `read_file`/`write_file`/`edit_file`/`apply_patch` reject
  `..`/absolute escapes, existing symlink escapes and dangling symlinks.
  Text reads/edits refuse files above 64 MiB before allocating them.
- **Secrets.** API keys and MCP OAuth tokens live in the OS keyring (labelled
  in-memory fallback if no keyring is available), never in config/UI/local
  storage; provider `Debug` output redacts keys; newer local MCP stdio
  servers get a scrubbed environment plus only explicitly declared `env`
  pairs.
- **Trust boundaries.** Desktop CSP is `default-src 'self'` with no inline
  or eval scripts; the main-window capability grants only event
  listen/unlisten to the webview. Markdown output escapes raw HTML and only
  links `http(s)`. `boc serve` binds loopback, requires a 256-bit token,
  checks Host/Origin, sends no CORS grant, and enforces header/body/rate
  limits. Repo/provider/MCP/web content is labelled untrusted in the system
  prompt.
- **Supply chain.** Both `Cargo.lock` files are audited in CI (OSV/RustSec
  and cargo-deny). GitHub Actions are pinned to full commit SHAs; a weekly
  security workflow runs gitleaks, Semgrep, dependency policy and the
  regression suite.

## Known limitations and accepted residual risks

These are stated plainly; none is a claim of complete penetration resistance.

1. **Semantic prompt injection cannot be eliminated.** Repository files
   (READMEs, `AGENTS.md`, comments, commit messages), web pages, MCP output
   and provider replies can still persuade a model to *propose* a harmful
   tool call. The approval gate limits impact; users should read the prompt
   detail and prefer "Allow once". `bash` is not OS-sandboxed once approved.
2. **"Always allow" is tool-wide, not call-scoped.** Approving it for `bash`
   stops prompts for every future `bash` call until revoked in Settings ->
   Permission rules / `boc permissions`. The prompt now says so explicitly.
3. **TOCTOU races.** Web-fetch DNS validation resolves before reqwest's own
   resolution (DNS rebinding is bounded by revalidation per redirect but not
   fully pinned); the file sandbox canonicalizes before open/write, so a
   same-user process swapping a path mid-operation could race it.
4. **Local code you enable is trusted.** Hooks, custom tools, formatters and
   language servers run local commands. Project hooks/tools are opt-in;
   project formatters can only disable, not add commands. Local MCP servers
   are user-installed third-party packages; their environment is scrubbed but
   they still run with user privileges and can read files the OS allows.
5. **Unsigned installers.** Windows binaries are unsigned until SignPath (or
   another signing route) is set up; verify `SHA256SUMS.txt` and provenance.
6. **Updates are check-only.** No download/install path exists yet; adding a
   real updater requires signed artifacts and a pinned public key.
7. **Dependency advisories.** Three known-unmaintained Linux-only crates
   (`zbus_names`, `zvariant`, `zvariant_derive`) come via `keyring`; no fixed
   upgrade exists. See `docs/DEPENDENCIES.md`.
8. **Platform test coverage.** CI marks 35 known Windows-failing tests as
   ignored on Windows; the Tauri shell's full bundle build is proven in
   Windows CI, not in the headless workspace. `scripts/check-shell-stub.py`
   type-checks a subset.

## Dependency and release checks

```
python3 scripts/audit-deps.py          # OSV/RustSec, both lockfiles
cargo deny --manifest-path Cargo.toml check
cargo deny --manifest-path src-tauri/Cargo.toml check
node --test "tests/ui/*.test.mjs"
cargo test --workspace --locked --no-fail-fast
```

Security CI lives in `.github/workflows/security.yml` (push, PR, weekly).
Developer rules and the Definition of Done for new tools/providers/UI code are
in [DEVELOPER_SECURITY_GUIDE.md](DEVELOPER_SECURITY_GUIDE.md).
