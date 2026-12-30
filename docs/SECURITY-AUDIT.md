# Security audit — round 16 (2026-12-17)

Scope: Rust core (`crates/core`), Tauri shell validation
(`src-tauri/src/main.rs`, read-only review — shell does not compile
on the dev VM), UI (`ui/app.js`) escaping/CSP. Method: manual review
of every place untrusted bytes enter (provider SSE, MCP stdio/HTTP,
LSP framing, OAuth callback, web fetch), secret handling, and
network timeouts; deterministic fuzz tests added for the parsers
(`crates/core/src/fuzz_tests.rs`, seeded, offline — no
cargo-fuzz/libFuzzer dependency, so this is property fuzzing, not
coverage-guided fuzzing). `cargo audit` is not installed on the VM
and was **not** run; dependency CVE status is unverified.

## Fixed this round

1. **API key in `Debug` output.** `OpenAiClient` derived `Debug`,
   so formatting/logging a client printed the raw API key. OAuth
   token types already redacted; the provider client now does too
   (`has_api_key: true`), with a regression test.
2. **Cleartext custom-provider URL.** `validate_base_url` accepted
   `http://` for any host despite its own error text promising
   "local endpoint" — a remote `http://` base URL would send the
   API key in cleartext. Now `http://` is loopback-only
   (`localhost`, `*.localhost`, loopback IPs incl. `[::1]`);
   remote must be `https://`. Tests added in the shell (uncompiled
   here, like the rest of the shell).
3. **Unbounded buffers (OOM from a hostile/broken peer):**
   - SSE parser: line/event cap 16 MiB, whole-stream cap 64 MiB
     (`MAX_SSE_LINE_BYTES` / `MAX_SSE_STREAM_BYTES`); exceeding
     either ends the stream with one terminal `Error` event.
     Invalid-JSON errors now echo at most 200 chars of payload.
   - LSP framer: header cap 8 KiB, message cap 32 MiB, checked
     length arithmetic (a `Content-Length` near `usize::MAX`
     previously overflowed `body_start + length`).
   - MCP stdio: per-message cap 16 MiB and a bounded (64) line
     channel — a flooding server gets pipe backpressure instead
     of queueing lines in RAM; a server that never sends `\n`
     can no longer grow a line without bound. Invalid UTF-8 on
     stdout is lossy-decoded and skipped as non-JSON noise
     (previously it silently killed the reader thread).
   - MCP streamable HTTP: reply body capped at 32 MiB, streamed.
   - Provider non-streaming responses (`/chat/completions`,
     `/models`, error bodies): capped reads (32 MiB / 64 KiB)
     instead of `resp.json()` / `resp.text()` on trust.
4. **No provider timeouts.** The provider client had no timeouts
   at all; a hung endpoint hung the turn forever. Now 15 s
   connect + 300 s read (between-bytes) timeouts; no total
   timeout, so long streams still work.

## Reviewed, already sound

- Web fetch: SSRF guard (scheme, embedded credentials, private/
  loopback/link-local/CGNAT/metadata IPs, IPv4-mapped IPv6,
  `localhost`/`.local` names), redirects followed manually with
  per-hop revalidation, body/text caps, untrusted-content label.
- OAuth: PKCE S256 only, `state` verified before code/error is
  accepted, loopback-only redirect listener, tokens redacted in
  `Debug`, stored in OS keyring.
- MCP adapter: server `readOnlyHint` never auto-allows; tools
  default to permission "ask"; bearer token redacted in `Debug`.
- Tool sandbox: project-root resolution rejects `..` and symlink
  escapes (deepest-existing-ancestor canonicalization).
- UI: markdown renderer escapes before formatting, links are
  `http(s)`-only with `rel="noreferrer"`; CSP is
  `default-src 'self'` with no `unsafe-inline` scripts; Tauri
  capabilities are minimal (core + dialog open/save).
- Update check: check-only stub, HTTPS (localhost excepted),
  256 KiB manifest cap, no download/install — so no unsigned-
  update risk yet. A real updater still needs signing first
  (see RELEASING.md).
- No `unsafe` in core/shell; no TLS-verification disabling.

## Residual risks (accepted / parked, not fixed)

- **DNS-rebinding TOCTOU in web fetch:** the SSRF check resolves
  the host, then reqwest resolves again; a hostile DNS could
  answer public-then-private. Fix is pinning the validated
  address (`ClientBuilder::resolve`) per hop — parked as it
  changes client construction per redirect.
- **Symlink TOCTOU in tool sandbox:** check-then-open race if a
  local process swaps a path for a symlink between resolve and
  use. Same-user local attacker model; accepted for now.
- **Hand-edited config:** `config.json` can still name a remote
  `http://` provider base URL (the UI validation above only
  guards the Settings form). It is the user's own file; a
  core-level refusal would also block legitimate local proxies
  in tests. Revisit if config ever becomes shareable.
- **Shell tools by design:** `bash`, hooks (`sh -c`/`cmd /C`),
  terminal PTYs and stdio MCP servers run arbitrary local
  commands. The control is the permission gate (default ask,
  project hooks opt-in); that model is intentional.
- **Dependency CVEs** — unverified at round 16; verified in
  round 17 (addendum below).
- **OAuth `state` comparison is not constant-time.** Loopback
  callback, 256-bit state; timing attack is not practical here.


## Round 17 addendum — dependency audit (2026-12-17)

`cargo audit` 0.23.0 was installed on the VM and run against both
lockfiles (1,654 RustSec advisories). It found one real
vulnerability: `libsqlite3-sys` 0.30.1 via `rusqlite` 0.32
(RUSTSEC-2026-0459 / CVE-2026-119375, medium, bundled C SQLite).
Fixed same round: `rusqlite` 0.44 (`libsqlite3-sys` 0.41.0), both
lockfiles, full suite green, no code changes. Unmaintained
warnings went 6 → 3 (`chrono` replaced by std-only
`crates/core/src/time.rs`; `portable-pty` 0.9 dropped
`serial`/`pin-utils`; remaining `zbus` stack via `keyring` on
Linux has no fixed upgrade). Final state: **0 vulnerabilities**
(workspace 292 crates, shell 531). One honest gap: the
yanked-crate registry check timed out on this VM, so confirming
runs used `--no-yanked` — yanked status is still unverified and
should be re-checked in CI before any release. Detail:
`docs/DEPENDENCIES.md`.

## Addendum - independent fortress audit (2026-12-26)

The historical sections above are kept as written. At the audited head
(`de6a860`) plus the audit fix series:

- Both lockfiles pass OSV/RustSec (`scripts/audit-deps.py`) and cargo-deny;
  `.github/workflows/security.yml` now runs gitleaks, Semgrep, dependency
  policy and the regression suite on every push/PR and weekly.
- The "hand-edited config can still name remote http" residual above is
  closed in code: `config.rs` validates every provider `base_url` with
  `endpoint_problem` (HTTPS, or HTTP only on loopback; no credentials/query).
- Desktop approval detail no longer truncates head-only at 500 characters;
  bidi/control characters are rendered visibly (F-01).
- Text file tools refuse files above 64 MiB before reading; the path sandbox
  refuses dangling symlinks (F-05, F-06).
- Local stdio MCP servers run with a scrubbed environment plus declared env
  pairs (F-10); the webview capability is event listen/unlisten only (F-04).
- Remaining accepted risks are listed in `SECURITY.md`; developer rules are
  in `DEVELOPER_SECURITY_GUIDE.md`. Full evidence lives in the audit handoff
  package, not in this historical document.
