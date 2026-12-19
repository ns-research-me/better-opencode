## Better OpenCode 0.1.0 — first release (v1)

Windows downloads:

- `Better-OpenCode_0.1.0_x64-setup.exe` — NSIS installer, per-user
  (no admin prompt), recommended.
- `Better-OpenCode_0.1.0_x64_en-US.msi` — MSI for managed installs.
- `Better-OpenCode_0.1.0_x64-portable.exe` — portable desktop app,
  no install. Needs the WebView2 runtime already present (ships
  with Windows 11 / most Windows 10); the installers fetch it
  silently if missing. Settings/sessions live in your user
  profile, not next to the exe.
- `boc_0.1.0_x64.exe` — the `boc` CLI (chat, terminal UI,
  serve/attach/ACP, doctor). Rename to `boc.exe`, put it on PATH.
  Shares the desktop app's sessions and keyring keys.
- `SHA256SUMS.txt` — SHA-256 of the four files above.

Verify before running (PowerShell, in the download folder):
`Get-FileHash .\Better-OpenCode_0.1.0_x64-setup.exe -Algorithm SHA256`
and compare the hash with that file's line in `SHA256SUMS.txt` —
they must match exactly; if they don't, delete the download and
fetch it again from the release page.

An open-source desktop coding agent: a friendlier OpenCode, built
as a headless Rust core with a Tauri 2 shell and a no-build-step
vanilla UI. MIT licensed.

The headline feature is **one-click MCP connect**: pick a server
from the catalog, sign in in your browser where OAuth is
supported, done — no JSON config files, no copy-pasting tokens
into a terminal. Secrets live in the OS keyring.


![Chat with tool cards and diff pane (DEMO mode, mock data)](https://raw.githubusercontent.com/ns-research-me/better-opencode/main/docs/screenshots/chat.png)

| One-click MCP catalog (DEMO) | `boc serve` web UI (real local server, fixture session) |
| --- | --- |
| ![One-click MCP catalog in DEMO mode with mock data](https://raw.githubusercontent.com/ns-research-me/better-opencode/main/docs/screenshots/mcp.png) | ![Served web UI from a real boc serve against a fixture session, loopback token-required badge visible](https://raw.githubusercontent.com/ns-research-me/better-opencode/main/docs/screenshots/serve.png) |

### Highlights

- **Streaming agent loop** with a permission gate evaluated on
  every tool call (reads/searches allowed by default; writes,
  shell, MCP and other mutating or egress calls ask first), plan/build modes, `@file` mentions, edit/regenerate,
  context compaction, and persistent sessions (SQLite, full-text
  search, export/import (JSON backup & restore; system messages
  and the project binding are dropped on import unless you keep
  the project), fork/branch a conversation — recorded usage is
  not copied, so costs never double-count; one sessions database
  shared by the app and the `boc` CLI). "Always allow" permission
  answers are auditable and revocable in Settings or via
  `boc permissions`.
- **Providers**: OpenCode Zen, Inferway, UncensoredLabs,
  Experiential Labs, OpenRouter, and custom OpenAI-compatible
  endpoints — bring your own account/key; free-model presets
  included. First-run wizard covers provider, key (Windows
  Credential Manager), project folder and permission defaults.
- **MCP catalog** with one-click connect over stdio and streamable
  HTTP, including OAuth 2.1/PKCE sign-in.
- **Review before you accept**: per-hunk diff accept/reject over
  undo snapshots, undo/redo, git worktree sessions.
- **Built-in tools**: file read/write/edit, search, shell, PTY
  terminal tabs, LSP diagnostics, gated web fetch/search, task
  list, parallel read-only subagents, image attachments.
- **Project context**: AGENTS.md instructions, memory files,
  Markdown skills, lifecycle hooks (project hooks opt-in only),
  Markdown custom slash commands.
- **Desktop**: tray icon, opt-in turn-complete OS notifications
  (fixed generic text — reply content never leaves the app),
  close-to-tray opt-in, English/Arabic UI with RTL, accessibility
  pass (focus trap, landmarks, contrast asserted in tests,
  reduced-motion/forced-colors), first-run onboarding.
- **Token usage & cost panel** from provider-reported usage;
  unknown pricing is counted separately, never guessed.
- **`boc doctor`**: read-only first-run diagnostics (config,
  sessions DB integrity, API-key presence only — values never
  shown, tool availability); creates and changes nothing.
- **`boc` CLI** (separate download above): interactive chat,
  full terminal UI (`boc tui`), headless server with web UI and
  attach (`boc serve`), ACP for editors, Markdown custom slash
  commands and code-defined custom tools — same core, sessions
  and permission gate as the desktop app.


### Coming soon

These areas work in basic/partial form today and are being finished next — full OpenCode parity is not claimed yet (16 present / 28 partial / 0 missing in the audit): custom agents/subagents, slash commands, config layering, 75+ providers, MCP resources/prompts, permission edge cases, hosted share links, LSP/formatters, custom tools, plugins, themes/keybinds, clipboard/notifications/updates, desktop tray/file tree, full TUI, serve/web/IDE, auth, stats, worktrees, and CLI extras.

### Honest limits (read before installing)

- **Installers are unsigned** until code signing exists —
  SmartScreen will warn on first run ("Windows protected your
  PC"): click **More info → Run anyway** only if the SHA-256
  check above matched. That warning is expected, not a bug.
- **Parity is partial, honestly**: against OpenCode's feature
  set this is 16 present / 28 partial / 0 missing (44 audited;
  [PARITY.md](PARITY.md) names every gap). Partial means the
  feature works but does not yet cover everything OpenCode's
  version does — expect rough edges there first.
- **First Windows build**: the desktop shell is proven by the
  first green Windows CI build and a smoke test of these exact
  artifacts, not by long field use. Tray icon, OS notifications
  and close-to-tray are opt-in and the least battle-tested part.
- **Free models are provider promos, not ours**: presets marked
  free (including Experiential Labs' DeepSeek abliterated model)
  depend on each provider's current free tier/promo, its limits
  and its terms; a promo can end or shrink at any time and the
  model can stop being free or available without an app update.
  You bring your own account/key for every provider; no key is
  bundled and no account is created with us.
- **Updates are check-only**: no endpoint is configured by
  default, download/install is not implemented, and the app never
  claims to be up to date.
- **Installer language**: the NSIS/MSI installers are
  English-only (no language selector). The app interface
  chrome is English/Arabic with RTL (first-run wizard or
  Settings → Language); longer Settings explanations, replies
  and tool output stay in their original language, and
  code/diffs/terminal stay left-to-right.
- **Voice input is a labelled stub**: no microphone is accessed,
  nothing is recorded or transcribed.
- Screenshots: chat/MCP shots are the UI in DEMO mode (mock
  data, labelled in-app); the serve shot is the real local web
  UI against a fixture session. Neither is a live provider
  backend.

### Security notes

- Dependency audit (OSV/RustSec, both lockfiles, re-run
  2026-12-19): 0 known vulnerabilities in 789 checked packages;
  3 known-unmaintained Linux-only Secret Service crates
  (RUSTSEC-2026-0370/0371/0372, no fixed upgrade, not compiled
  into the Windows build) are reported as warnings. A
  bundled-SQLite CVE found during development (RUSTSEC-2026-0459)
  was fixed by upgrading `rusqlite`. The yanked-crate check still
  needs a CI run where the registry is reachable.
- Parser hardening: capped buffers everywhere untrusted bytes
  enter (SSE, LSP, MCP stdio/HTTP), provider timeouts, API keys
  redacted in `Debug`, cleartext custom-provider URLs refused
  off-loopback. Detail: [SECURITY-AUDIT.md](SECURITY-AUDIT.md).

