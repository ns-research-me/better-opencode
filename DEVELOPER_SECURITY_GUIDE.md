# Developer security guide

This guide is the Definition of Done for security-relevant changes. The
threat model is simple: **the model and everything it reads are untrusted**
(repository files, READMEs, AGENTS.md/project context, comments, commit
messages, web pages, MCP servers, provider replies). Rust code, the vanilla
UI and the approval gate are the trusted computing base.

## 1. Trust boundaries

| Data | Trust | Rules |
| --- | --- | --- |
| User prompt / explicit approvals | trusted intent for one action | never silently widen a rule; focus Deny in approval modals |
| Repository files, READMEs, instructions, memory, skills | untrusted content | data only; never auto-approve because a file says so; project config is tighten-only |
| Provider responses (text, tool calls, usage) | untrusted | strict argument validation, size/time caps, no panics, never echo secrets |
| MCP servers / LSP / web pages | untrusted third party | capability-gated, default ask, caps/timeouts, scrub env for stdio MCP |
| Config from project checkout | untrusted | may only tighten permissions, disable providers/MCP/websearch/share, never enable commands/formatters/hooks/tools |
| User/global config + OS keyring | trusted user setting | secrets only in keyring; literal keys in config are warned and redacted |
| Webview (Tauri UI) | potentially compromised by XSS | least-privilege capabilities, CSP, textContent/esc, commands validate everything |

## 2. Adding an agent tool

- [ ] Default is **ask**. A tool may return `read_only() == true` only if it
      cannot mutate local or remote state. Plan mode and read-only subagents
      trust that claim.
- [ ] Name is normalized in `gate_tool_name` if it aliases an existing gate;
      MCP/custom tools stay in their own namespace and cannot shadow built-ins.
- [ ] Strict argument validation: reject unknown keys and conflicting
      spellings by *name without echoing values*; cap string/array sizes.
- [ ] File paths go through `ToolContext::resolve` (the only sandbox entry
      point); never join model input to a path yourself. Do not follow
      symlinks for new mutations; never use `remove_dir_all` on model input.
- [ ] Subprocesses: fixed argv, no shell interpolation (`Command::new`), set
      `env_clear` plus an explicit allowlist, a timeout, output caps and
      `kill_on_drop(true)`. Never let model arguments become flags/argv.
- [ ] Output is bounded (`ctx.tool_output.truncate_output`), errors are
      concise and never include secrets or raw provider payloads beyond a
      small capped snippet.
- [ ] Permission resource (`tool_detail`) names the actual target (command,
      path(s), URL, agent type), never a benign `description` field.
- [ ] Approval UI shows both ends of long detail, escapes bidi/control
      characters, and labels tool-wide "Always allow" scope for `bash` and
      file mutations.
- [ ] Tests: unit tests for validation/refusal paths, sandbox escape tests
      (including symlink/dangling-symlink cases where the OS supports them),
      a static UI contract if the shell/modal is involved, and a test that
      fails on the pre-fix code.

## 3. Adding or changing a provider / model

- [ ] Base URL passes `endpoint_problem`: HTTPS anywhere, HTTP only on
      loopback; no embedded credentials, query or fragment.
- [ ] API keys: OS keyring through `SecretStore` or an env var name; never
      written to config by the app, never returned to the UI, never logged.
      Redact in `Debug` (`has_api_key: true`).
- [ ] Project config cannot define providers or choose default model; only
      trusted/global/user layers can. Project layers may only tighten
      `disabled_providers`/`enabled_providers`, policies and budgets.
- [ ] Bound all reads: timeouts (connect/read), stream line/whole-stream caps,
      non-streaming body caps, retry count caps. Malformed/empty/partial
      responses must return an error, never panic.
- [ ] Streaming parser invariants: chunking must not change the result; at
      most one terminal event; caps trip before unbounded allocation.
- [ ] Do not forward untrusted repository/web/MCP text as a system prompt or
      tool result without an explicit untrusted-data label.
- [ ] Update `docs/SECURITY-AUDIT.md`/`SECURITY.md` for any new egress
      destination (privacy claim: no telemetry, no default update endpoint).

## 4. UI and webview rules

- [ ] Render untrusted text with `textContent` or `esc()` inside an HTML
      template. `renderMarkdown` escapes first and only emits a small tag /
      attribute allowlist; links are `http(s)` or `#fragment` with
      `rel="noreferrer"`. Never pass unescaped values into `innerHTML`.
- [ ] Banned in `ui/`: `eval`, `new Function`, string `setTimeout/setInterval`,
      `document.write`, `insertAdjacentHTML`, `outerHTML =`, inline
      `on*=` handler attributes, `javascript:` hrefs. `.semgrep/ui-rules.yml`
      enforces this in CI.
- [ ] No CDN scripts/styles, no remote images in transcript rendering
      (`img-src 'self' data:`), no inline `<script>` in `ui/index.html`
      (Tauri CSP is `script-src 'self'`).
- [ ] Webview capability stays least privilege: `ui/app.js` uses only
      `window.__TAURI__.core.invoke` and `window.__TAURI__.event.listen`.
      Adding another Tauri JS API requires updating
      `src-tauri/capabilities/default.json` **and** the capability regression
      test. Never use `core:default`, `allow-emit`, `dialog:allow-*`,
      `shell:*` or `fs:*` from JS.
- [ ] Rust `#[tauri::command]` handlers validate every argument: identifiers
      (session ids), enums (`decision` fails closed to Deny), size caps,
      numeric ranges. Never return secrets. Never trust a `tool` name sent by
      the UI when the backend knows the pending call.
- [ ] Events from Rust are the only source of agent state; the webview must
      not be able to forge backend events (no `allow-emit`).
- [ ] Approval modals: focus the safe choice, Esc cannot dismiss, detail is
      scrollable/isolated, and long detail preserves head and tail.
- [ ] i18n: variables are interpolated as text; never inject translations as
      HTML. Arabic/RTL chrome must keep code/diff/terminal LTR.

## 5. `boc serve` (local web server)

- Loopback bind by default; non-loopback requires explicit flag + warning.
- Token always required on `/api/*` (32 random bytes, constant-time compare);
  token file written 0600 on Unix; no CORS grant; Host + Origin exact match.
- Exact-match routes, no percent-encoded path segments, no static file server.
- Reject Transfer-Encoding, duplicate Host/Content-Length/Authorization,
  oversized headers/bodies; body cap 256 KiB (16 MiB only for authenticated
  turn route); per-address rate limits.
- The served page renders all data with `textContent`. Any change must keep
  it that way and avoid adding user data to HTML attributes/URLs.

## 6. Secrets, config and logging

- Store provider keys and OAuth/MCP tokens in the OS keyring; in-memory
  fallback is labelled and never written to disk.
- Never put secrets in `Debug`/`Display`, logs, error messages, snapshots,
  analytics (none exist), or approval detail. Redact assignments/tokens in
  share/export paths.
- Local MCP stdio servers get `env_clear` + minimal runtime allowlist +
  user-declared `env`; do not add secret-shaped names to the default
  allowlist. Custom tools keep their declared-name allowlist.
- Config changes in a project checkout may only tighten; flags like
  `enable_project_hooks` / `enable_project_tools` default to false.

## 7. Supply chain and CI

- Every `uses:` in `.github/workflows/*.yml` is pinned to a 40-hex commit
  SHA with a version comment. Dependabot/Renovate may bump pins, but a major
  bump needs a changelog read and CI run.
- Tool versions in `security.yml` (`gitleaks`, `semgrep`, etc.) are pinned.
- New dependency: check license (see `deny.toml` allowlist), advisories, and
  source; both lockfiles are checked (`scripts/audit-deps.py` + cargo-deny).
- Release builds run tests/clippy/fmt/UI/staging/smoke, generate
  `SHA256SUMS.txt`, and attest provenance. Never upload locally built binaries
  as if CI-built. Signing (SignPath) stays a separate approved step.
- Two allowlisted gitleaks false positives exist in `.gitleaks.toml` (docs/test
  markers). Add a line-targeted allowlist entry only with a written reason.

## 8. Definition of Done (security-relevant change)

1. Threat considered: which STRIDE category and trust boundary? Update the
   threat model if a new surface/egress appears.
2. Root-cause fix with at least two independent defense layers where
   applicable; fail closed by default.
3. Regression test that **fails on the pre-fix code** (or an equivalent
   mutation check) plus a harder variant re-test.
4. `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`,
   `cargo test --workspace --locked --no-fail-fast`, `node --test "tests/ui/*.test.mjs"`.
5. `python3 scripts/audit-deps.py`, cargo-deny both lockfiles, Semgrep on
   `ui/`, gitleaks history + tree (all available in `security.yml`).
6. Docs updated: `SECURITY.md` for model/limitations, README/help/completions
   for user-visible behavior, this guide for new secure patterns.
7. No performance regression >10% on the startup/UI-test benchmark recorded
   in the audit scorecard.

## 9. Quarterly re-audit procedure

1. Re-run the baseline: clean clone, `cargo build`, `cargo test`, UI tests,
   `scripts/audit-deps.py`, cargo-deny, Semgrep, gitleaks (`fetch-depth: 0`).
2. Review the living risk register (owners + review dates); re-score top 10
   risks; close or re-accept each with evidence.
3. Re-run `bo-audit/harness/serve_live_probe.py` and
   `markdown_xss_probe.mjs` (or `scripts/security-check.*` equivalent), plus
   the seeded-fault checks; every miss becomes a new CI rule/test.
4. Re-run the guardrail/injection payload suite against at least two provider
   models if credentials exist; otherwise update `MODEL_GUARDRAIL_MATRIX.md`.
5. Verify release artifacts: `SHA256SUMS.txt`, `gh attestation verify`, and
   (once enabled) Authenticode signature.
6. Publish an updated assurance case + scorecard; file findings as issues and
   land atomic commits with finding IDs.
