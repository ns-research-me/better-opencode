# Architecture

Better OpenCode (name undecided) is split so that everything testable is
headless, and the GUI is a thin shell that can be replaced.

```
┌────────────────────────────────────────────────────────────┐
│ ui/  vanilla HTML/CSS/JS, no build step                    │
│      sidebar (search, rename/fork/delete, project folder) ·     │
│      model picker · usage panel                            │
│      plan/build toggle · chat · tool cards · diff          │
│      @file autocomplete + chips · edit/regenerate actions  │
│      compaction divider · task panel · undo/redo buttons  │
│      image attachments (attach/paste/drop, thumbnails)    │
│      subagent cards (nested child activity)                │
│      MCP catalog modal · permission/question modals · terminal │
│      settings (theme, API keys, custom provider, project  │
│      context, custom commands, update check) · export                     │
│      command palette (Ctrl+P) · light/dark themes    │
└──────────────┬─────────────────────────────────────────────┘
               │ window.__TAURI__.core.invoke(command, args)
               │ events: agent-event {type, data} (whole turn),
               │         mcp://oauth-complete,
               │         terminal://output, terminal://exit
┌──────────────▼─────────────────────────────────────────────┐
│ src-tauri/  Tauri 2 shell (standalone crate, excluded      │
│             from the workspace so core builds without GUI) │
│      AppState: SessionStore, PermissionGate, secret store  │
│      (OS keyring / in-memory fallback), live MCP servers   │
│      (stdio + streamable-HTTP), pending OAuth + permission │
│      prompts, current project folder, PTY, per-session     │
│      task lists + undo snapshot stacks                     │
└──────────────┬─────────────────────────────────────────────┘
               │ direct Rust calls
┌──────────────▼─────────────────────────────────────────────┐
│ crates/core  boc-core                                      │
│   provider      presets (Zen/Inferway/UncensoredLabs/      │
│                 Experiential Labs/OpenRouter/custom) +     │
│                 shared resolution                          │
│                 against config (configured custom,         │
│                 config-only providers, endpoint safety),   │
│                 OpenAI-compatible client, SSE parser;      │
│                 opt-in transient-failure retries           │
│                 (RetryPolicy, round 62: 408/429/5xx +      │
│                 connect failures before content streams,   │
│                 backoff + Retry-After, retrying event;     │
│                 CLI --retries, default off, shell unset);  │
│                 sampling controls (round 63, seed round    │
│                 65, reasoning effort round 66, top-p       │
│                 round 75, penalties round 76, parallel     │
│                 tool calls round 77, stop sequences        │
│                 round 78, response format round 79,        │
│                 tool choice round 80, top-k round 81,     │
│                 min-p round 82:                            │
│                 SamplingParams                             │
│                 temperature 0-2 + top_p 0-1 +              │
│                 top_k 1-1000 (not in the OpenAI spec) +    │
│                 min_p above 0 to 1 (likewise) +            │
│                 frequency/presence penalties -2..2 +       │
│                 max_output_tokens cap + seed 0..2^31-1 +   │
│                 reasoning_effort minimal|low|medium|       │
│                 high|max (Experiential Labs: low|high|     │
│                 max only, no parallel_tool_calls) +        │
│                 parallel_tool_calls true|false (sent only  │
│                 with tools) + stop_sequences 1-4           │
│                 delimiters (sent as stop array) +          │
│                 response_format text|json (sent as         │
│                 {"type":...}; stripped on compaction) +    │
│                 tool_choice auto|none|required (sent       │
│                 only with tools; unset keeps "auto"),      │
│                 one validator, flag-over-config            │
│                 resolution with sources; unset = field     │
│                 not sent)                                  │
│   agent         streaming agent loop + async permission    │
│                 gate hook (legacy non-streaming kept);     │
│                 AgentMode plan/build enforcement; turn     │
│                 budget (max_steps, default 25, + optional  │
│                 wall-clock timeout dropping the in-flight  │
│                 call — CLI --max-steps/--timeout)          │
│   tools         built-in tools, sandboxed to project root; │
│                 read_only classification for plan mode;    │
│                 retain_only allowlist (round 64) +        │
│                 retain_excluding denylist (round 68:      │
│                 removed tools absent, not hidden);        │
│                 round 344 `glob`, 345 `grep` by `search`  │
│   todos         todo_write/todo_read tools + shared store; │
│                 one in_progress max, listener = persist+UI │
│   snapshots     undo/redo file snapshots captured by       │
│                 write_file/edit_file (in-memory, capped,   │
│                 divergence-refusing; bash not captured)    │
│   subagent      task tool: read-only child AgentLoop on    │
│                 the same provider, plan mode, no nesting,  │
│                 step/timeout caps, events forwarded;       │
│                 consecutive calls run in parallel (agent)  │
│   mentions      @file parse/expand (sandboxed, capped,     │
│                 outcome-reported) + project file listing   │
│   sessions      SQLite store: sessions + JSON messages,    │
│                 rename / fork / pin / archive / delete /       │
│                 replace_messages (atomic transcript swap) /│
│                 truncate_messages + rerun validation /     │
│                 per-session task list (session_todos) /    │
│                 full-text search / usage_events            │
│   memory        MEMORY.md files (user + project topic      │
│                 dirs): discovery, caps, symlink refusal,   │
│                 gated remember append + memory_search      │
│   usage         pricing resolution (override > provider >  │
│                 free; else unknown) + aggregation;         │
│                 round 284 windowed/project stats          │
│                 (summarize_stats, UTC days) behind        │
│                 `boc stats --days/--models/--cost/        │
│                 --project/--json`; round 285 the          │
│                 desktop panel slices too                  │
│                 (get_usage_stats, core-validated,         │
│                 UsageStatsReport DTO, no path back);      │
│                 round 286 tool outcomes (name +           │
│                 ok/error only, tool_events table)         │
│                 slice as `boc stats --tools` + the        │
│                 panel's Tools table; round 287 the        │
│                 cache/reasoning split records as          │
│                 reported (nullable usage_events           │
│                 columns, reporting counts, cached         │
│                 share; cost stays at the input rate);     │
│                 round 288 `--year <YYYY>` slices that     │
│                 whole UTC calendar year (exact civil      │
│                 math) + panel This year (UTC) preset      │
│   compaction    token estimate + summary planning (auto in │
│                 loop, manual compact_messages_manual);     │
│                 summary is a user msg, divider in UI       │
│   permissions   rule gate: allow / deny / ask, persisted;  │
│                 explain / revoke / reset (round 24); CLI   │
│                 ask postures: stdin prompt (default),      │
│                 --yes auto-approve, --deny-asks deny       │
│                 without prompting (round 74) — rules       │
│                 decide first under every posture           │
│   mcp           catalog, mcp.json install; mcp::client:    │
│                 stdio + streamable-HTTP transports, agent- │
│                 tool adapter (mcp__<server>__<tool>)       │
│   oauth         OAuth 2.1 + PKCE discovery/registration/   │
│                 loopback redirect/refresh                  │
│   keyring_store OS keyring secrets, labelled in-memory     │
│                 fallback, never plaintext on disk          │
│   diff          unified diff generation                    │
│   terminal      PTY sessions (portable-pty)                │
│   lsp           lsp_diagnostics + lsp operations: real    │
│                 language servers over stdio (28 catalog  │
│                 definitions + custom), pooled per server │
│                 (warm reuse, idle reaper), honest errors   │
│   web           web_fetch/web_search: SSRF-guarded,        │
│                 permission-gated, untrusted-labelled;     │
│                 round 342/343 `websearch` config (false   │
│                 removes web_search, trusted/user exa/     │
│                 tavily/firecrawl/parallel/tinyfish/       │
│                 perplexity/random, keys env-only,         │
│                 project disable-only)                     │
│   config        config.json (non-secret settings only)     │
│   commands      Markdown custom/plugin slash commands:     │
│                 discovery (.boc/.opencode/user/plugins),   │
│                 frontmatter, $ARGUMENTS/$1-$9 expansion,   │
│                 shell syntax never executed                │
│   instructions  AGENTS.md loading: user + repo ancestors  │
│                 to the .git boundary, CLAUDE.md fallback,  │
│                 caps, symlink refusal, prompt rendering    │
│   skills        Markdown skills (SKILL.md folders + flat): │
│                 .boc/.opencode/.claude/.agents/user/plugin │
│                 discovery, name+description prompt index,  │
│                 read-only load_skill tool + resources      │
│   hooks         lifecycle shell hooks (turn/tool events):  │
│                 matcher globs, JSON stdin, block/context,  │
│                 timeouts; user always on, project opt-in   │
│   custom_tools  code-defined tools (371-389): JSON         │
│                 manifests naming an argv (one tool, or a   │
│                 multi-tool `tools` map as <file>_<export>),│
│                 schema-validated args + directory/         │
│                 worktree/session/agent/abort context,      │
│                 scrubbed env, caps; user/global trusted,   │
│                 project opt-in, gate asks; TS/JS named     │
│                 unsupported, never executed                │
│   export        session export/import: Markdown + JSON     │
│                 rendering (shell dialog + CLI share it),   │
│                 validated JSON restore (system messages +  │
│                 project binding dropped unless kept),      │
│                 whole-library backup (manifest + SHA-256   │
│                 per file), verify (same validation, no     │
│                 import) and restore sharing load_backup;   │
│                 exact-duplicate skip on import/restore +   │
│                 read-only duplicate-group finder (dedupe)  │
│   doctor        read-only diagnostics (boc doctor): config /│
│                 mcp.json sanity, sessions DB integrity     │
│                 (read-only open; legacy/second DB reported,│
│                 never moved), key presence only,           │
│                 git/npx/uvx/LSP availability, hooks state  │
│   config        config.json load/import, read-only      │
│                 inspection (round 49: boc config —      │
│                 unknown/typo'd keys named with a        │
│                 did-you-mean, effective config redacted,│
│                 env overrides sourced; validate gate;   │
│                 round 122: get <key> — one key's        │
│                 effective redacted value + source, bare │
│                 on stdout, exit 1 when unset) +         │
│                 narrow editing (round 50: set/unset —   │
│                 fifteen keys only (stop_sequences as a   │
│                 JSON array), raw-JSON edit so              │
│                 unknown keys/secrets preserved in file, │
│                 never printed; dry-run/no-op write      │
│                 nothing; temp file + rename)            │
│   paths         one shared sessions.db location (config   │
│                 dir) + legacy data-dir migration (round 25)│
│   completions   static shell completion scripts (round 47):│
│                 one command/subcommand/flag spec -> bash/  │
│                 zsh/fish/PowerShell; names only, no dynamic│
│                 session/model lookup; spec pinned to the   │
│                 CLI dispatch table by a unit test; also    │
│                 validates help topics (round 48: boc help │
│                 <command> [<subcommand>] excerpts the one  │
│                 usage text, exact-position --help only)    │
│   update        check-only auto-update stub: semver +      │
│                 manifest parse, optional HTTPS check; no   │
│                 endpoint/installer/signing by default      │
└────────────────────────────────────────────────────────────┘
crates/cli  headless CLI over boc-core (same core, no GUI)
```

The workspace (`crates/core` + `crates/cli`) passes 499 tests
(494 unit + 5 end-to-end mock-provider) with
`cargo test` on a machine with no GUI libraries; `src-tauri` is
excluded from that workspace (below).

## UI (`ui/`)

Five files, no framework, no bundler: `index.html`, `styles.css`,
`app.js`, `i18n.js` (en/ar dictionaries + `data-i18n` application;
also a CommonJS module so `tests/ui/i18n.test.mjs` imports the shipped
strings), and `theme-init.js` (resolves theme and locale — `lang`/`dir`
included — before first paint; external because the Tauri CSP blocks
inline scripts). Restrained
light/dark themes over one set of CSS variables, system fonts,
monospace for code/diff/terminal (the terminal stays dark in both).

The bridge is one function: `invoke(cmd, args)`. If
`window.__TAURI__` is absent (plain browser), the same calls are answered
by an in-file mock and the UI shows a DEMO badge — so the interface can
be reviewed without building Rust, and demo data is never mistaken for
real data. `?scene=chat|permission|mcp|settings|custom-provider|diff|compaction|plan|tasks|attachments|tools|palette|light|commands|updates|context|search|usage|memory|worktrees|hunks|terminals|onboarding|arabic|arabic-onboarding|desktop|voice` is a DEMO-only
deep link used for the documentation screenshots in
`docs/screenshots/`; it is ignored with a real backend.

Rules the UI keeps:

- **API keys never touch browser storage.** They are read from password
  fields, sent once via `set_api_key`, and cleared from the DOM. The only
  `localStorage` entries are the selected model id (`boc.model`),
  the plan/build mode (`boc.mode`), the theme preference
  (`boc.theme`: system/light/dark; System follows the OS live), the
  locale (`boc.locale`: en/ar), the interface zoom
  (`boc.zoom`: whole percent 75–200, round 184), the
  line-wrap preference (`boc.wrapLines`: code/diff
  lines wrap instead of scrolling sideways, round
  185), the follow-streaming mode
  (`boc.followMode`: smart/always/never, round
  186), the interface density
  (`boc.density`: compact/comfortable/spacious
  spacing, round 187), the transcript width
  (`boc.transcriptWidth`: narrow/standard/wide/
  full reading column, round 188), the motion
  preference (`boc.motion`: system/reduced/full
  animation, round 189), the contrast
  preference (`boc.contrast`: system/standard/
  high palette strength, round 190), the
  send-key preference (`boc.sendKey`:
  enter/ctrl-enter composer submit key,
  round 191), the onboarding-done flag
  (`boc.onboarded`) and the turn-complete notification opt-in
  (`boc.notifyTurnComplete`) — UI preferences, never secrets.
  Close-to-tray is not localStorage: the shell must read it, so it
  lives in `config.json` (`close_to_tray`).
- All model/tool/diff text is HTML-escaped before insertion.
- The permission modal cannot be dismissed with Esc or a backdrop click;
  it requires an explicit Allow once / Always allow / Deny.
- The question modal (round 218, `question` tool) is the opposite:
  Esc/backdrop/Dismiss cancels the question and the agent continues
  without an answer; Submit sends the picked/custom answers. The
  shell validates answers against the questions asked
  (`respond_question`) before unblocking; the CLI offers the tool
  only on a terminal stdin and `--yes` never answers it.
- While a turn (or `!shell`) runs, the composer queues prompts
  instead of locking (round 91, UI-only): `queueModeActive()` is
  exactly busy-and-not-permission-paused, Send reads Queue, and
  `drainQueue()` runs from every finish path (`runTurnUi`,
  DEMO `answerPermission`, `runShellEscape`) only after a clean
  finish — a stopped/failed turn calls `holdQueue()` and waits
  for an explicit Send-next. Entries bind session + mode at
  queue time; a head entry for another session holds rather
  than landing in the wrong transcript. Built-in slash actions (except `/stop`, `/queue`,
  `/history`, `/notify`, `/tray`, `/voice`, `/status`,
  `/mode`, `/context` status/refresh, `/drafts`
  status/clear/remove, `/jump`, `/archived`, `/pinned`
  status, `/copy` status/numbered management,
  `/thinking`, `/details`, `/theme`, `/tasks`, `/find`,
  `/sidebar`, `/diff` and `/terminal`) and
  `!shell` refuse to queue with the text kept in the
  composer; attachments cannot stage mid-turn. The queue is
  in-memory only, like prompt history — no storage key.
- Every dialog goes through the `openModal`/`closeModal` stack in
  `app.js`: opener recorded, focus moved in, Tab trapped in the topmost
  dialog, `#app` inert while any dialog is open (where supported),
  focus restored on close. Esc closes only the topmost dialog.
- Localisation is chrome-only by design (see README): `data-i18n` /
  `data-i18n-attr` in `index.html` plus `t()` for strings `app.js`
  re-renders. Layout mirrors with CSS logical properties; code-shaped
  surfaces (`.diff-body`, terminal, `.tool-card`, `#diff-review`) are
  pinned `direction: ltr`, message bodies are `dir="auto"`.
- The onboarding wizard is a dialog like any other; its key step calls
  the same `set_api_key` and its folder step the same
  `pick_project_folder` as the rest of the UI — no parallel paths.
  It auto-opens only when `boc.onboarded` is unset and no `?scene=`
  is present.
- UI tests: `node --test "tests/ui/*.test.mjs"` (dictionary parity,
  Arabic-script coverage, HTML/`t()` key coverage, a11y hooks, WCAG
  contrast ≥ 4.5:1 both themes, plus `desktop.test.mjs`: voice-stub
  honesty/no-mic-APIs, notification policy, tray/close-to-tray wiring;
  `permissions.test.mjs`: rule-manager wiring, DEMO honesty,
  mid-turn edit refusal) — 19 tests and `node scripts/check-ui.mjs`
  (headless Chromium over the DEMO scenes: first-run wizard, Arabic
  RTL, scene isolation). Neither exercises the Tauri shell.
- A turn is rendered from `agent-event` events, not from the
  `send_message` return value (which aggregates the same turn); the UI
  tracks what already streamed so nothing renders twice. The shell also
  emits legacy `permission://request` / `agent://diff` duplicates of two
  event types — the UI deliberately does not listen to those.
- The terminal panel is a coloured log view over a real PTY: typed
  commands are echoed by the PTY itself (the UI must not echo them
  again). ANSI SGR colours/styles are rendered by a small stateful
  parser (16/256/truecolor, bold/dim/italic/underline/strike/
  inverse; state and split escape sequences carry across output
  chunks, DOM built with `textContent` only); cursor-movement and
  other control sequences are stripped, not emulated — it is not a
  full terminal emulator, and the panel note says so.
- Session pin/archive/rename/fork/delete and the project-folder
  picker call the shell commands of the same names. The UI probes
  them on first use so an older shell without them fails honestly
  and disables the control; in DEMO, pin/archive/rename/fork/delete
  are simulated locally and labelled, and the picker is disabled.
  Pin/archive are core `set_pinned`/`set_archived` (`pinned_at`/
  `archived_at` columns, migrated in place): `list` orders pinned
  first and archived last, a session is never both (pinning
  unarchives, archiving unpins), neither bumps `updated_at`, a
  fork inherits neither, archived sessions stay in search (hits
  flagged) and backups, and export/import preserve the state
  (both-set or negative timestamps refused on import). The
  sidebar hides archived sessions behind an Archived (n) toggle;
  archiving the open session selects the next active one. CLI:
  `boc sessions pin|unpin|archive|unarchive <id-or-prefix>` and
  `boc sessions [list] [--pinned|--archived]
  [--max-count <n>|-n <n>] [--format table|json|--json]`
  (round 364: the limit keeps the first N of the list's own
  pinned/recent/archived order after the filter, the text
  form names the cut, and JSON gains max_count/total/
  truncated only when a limit is set). Rename is core-validated
  (trimmed, non-empty, at most 200 chars — refused, not
  truncated) and, like pin/archive, does not bump `updated_at`:
  organising a session is not activity, so it neither reorders
  the list nor resets the archive-stale clock. One session's
  metadata plus message/system counts, stored payload, tasks
  by status and recorded usage (unpriced records counted) is
  core `detail` behind read-only
  `boc sessions show <id-or-prefix> [--json]`;
  `boc sessions rename <id-or-prefix> <title...>` is the
  sidebar rename from the terminal, and
  `boc sessions delete <id-or-prefix> [--yes] [--json]` is
  the sidebar delete: dry-run preview by default (what
  cascades, pinned/worktree warnings, archiving offered as
  the reversible option), `--yes` deletes via core
  `delete_returning_detail`, which captures the detail
  report in the delete transaction. Bulk cleanup of the active
  list is core `stale_candidates` / `archive_stale_before` behind
  `boc sessions archive-stale --inactive-days <days>
  [--include-worktrees] [--yes] [--json]`: candidates are active,
  unpinned and inactive since the cutoff (inactivity from
  `updated_at`); the CLI is dry-run by default with an explicit
  age (no default), and the archive runs in one transaction
  re-checking each row's active/unpinned/inactive condition so a
  session pinned or touched after the preview aborts the operation
  instead of being archived. Nothing is deleted and `updated_at`
  is untouched; the archive stamp may not predate the cutoff, so
  the prune clock starts at archiving and a just-archived session
  is never immediately prune-eligible. Worktree-bound sessions
  are skipped and reported unless included (checkout/branch never
  touched). CLI-only; no desktop-UI bulk-archive button yet.
  Choosing a threshold is core `library_stats` behind
  `boc sessions stats [--json]`: read-only counts (active = not
  archived, pinned a subset), stored message-payload bytes
  (message JSON incl. image data — explicitly not the database
  file size, which also holds indexes/free pages/WAL),
  cumulative 30/90/180-day buckets in exactly the archive-stale
  and prune candidate shapes (pinned excluded from both; the
  worktree-bound share reported separately because bulk
  operations skip it by default), and the five largest sessions
  by payload. A corrupt both-pinned-and-archived row counts in
  the raw totals but in neither bucket. CLI-only; no desktop-UI
  stats surface yet. Bulk cleanup of the archive is
  core `prune_candidates` / `prune_archived_before` behind
  `boc sessions prune --older-than <days> [--include-worktrees]
  [--yes] [--json]`: candidates are archived at/before the cutoff
  (age from `archived_at`, never `updated_at`) with `pinned_at IS
  NULL` as defence in depth, previewed with message/usage/todo
  counts; the CLI is dry-run by default with an explicit age (no
  default), and the delete runs in one transaction re-checking
  each row's archived/pinned/cutoff condition so a session
  unarchived after the preview aborts the prune instead of being
  deleted. Worktree-bound sessions are skipped and reported
  unless included, and including them deletes only the session
  row — checkout/branch removal stays the separate worktree
  action. CLI-only; no desktop-UI prune button yet. Reclaiming
  the freed space is core `database_size` / `compact` behind
  `boc sessions compact [--yes] [--json]`: the preview is
  read-only page/freelist accounting plus real file/WAL sizes
  (the reclaimable figure is the free-page share, labelled an
  estimate — a rebuild also packs partly-empty pages); `--yes`
  refuses on a failed pre-compact `quick_check` or a database
  held by another connection, checkpoints/truncates the WAL,
  `VACUUM`s (rebuild from live data only, so deleted/pruned
  bytes in free pages/WAL are not carried over), checkpoints
  again, verifies live session/message counts across the
  rebuild and re-checks integrity. No session is deleted;
  backups/other copies are untouched, so it is hygiene for
  this file, not secure erasure. CLI-only; no desktop-UI
  compact button yet. Finding copies a double restore already
  left behind is core `find_duplicate_groups` (in `export`,
  reusing the round-33 exact-match rule stored-to-stored:
  title ignoring `(imported)` suffixes, non-system messages,
  task list by content/status/priority) behind
  `boc sessions dedupe [--json]`: bucketed by title/message/
  todo counts, then exact-compared inside a bucket, so the
  scan does not compare every pair. Blank sessions (no
  non-system messages, no task list) never group and
  near-duplicates/forks that continued never match. Each
  group suggests a keeper — irreplaceable worktree/project
  binding, usage history and system messages first, then
  pinned/active, original title, oldest; deterministic
  tie-breaks — and warns about metadata a redundant copy
  carries that the keeper does not (pin, archive state,
  binding, usage, system messages), with redundant stored
  message-payload bytes labelled payload, not file size.
  Plain `dedupe` is a read-only finder: nothing is
  deleted/archived/changed. The round-35 apply step is core
  `plan_duplicate_archive` / `archive_duplicate_copies`
  behind `boc sessions dedupe --archive-copies [--yes]`
  (dry-run preview by default): redundant copies are archived
  in one transaction (`SessionStore::archive_sessions`
  re-checks each row active/unpinned/not-worktree-bound, a
  changed row aborts all), the keeper is untouched, nothing
  is deleted (transcript/todos/usage/bindings stay with the
  archived copy, search flags it, unarchive reverses it, the
  prune clock starts at the stamp), and pinned,
  worktree-bound, already-archived copies — plus an active
  copy whose keeper is archived — are skipped with reasons.
  The round-36 permanent second step is core
  `plan_duplicate_delete` / `delete_archived_duplicate_copies`
  behind `boc sessions dedupe --delete-archived-copies
  [--yes]` (dry-run preview by default): only redundant
  copies already archived and carrying nothing the keeper
  does not duplicate are eligible — active/pinned/
  worktree-bound copies and copies with usage records, extra
  system messages or a different project binding are skipped
  with reasons — the deletes are one transaction
  (`SessionStore::delete_archived_sessions` re-checks each
  row archived/unpinned/not-worktree-bound, a changed row
  aborts all), the keeper keeps the transcript/task list,
  and freed pages stay in the file until `compact`. The two
  steps cannot combine in one run and `--yes` alone is
  refused by name. CLI-only; no desktop-UI dedupe surface
  yet.
  Fork is core
  `SessionStore::fork`: one transaction copies the session row,
  message payloads verbatim and (full fork only) the task list;
  `keep_messages` branches from an earlier point with an empty
  task list; a truncated fork's branch point is checked in
  core (round 141) — stranding a tool call without its
  result, or keeping an orphan result, refuses and creates
  nothing, for CLI `--upto` and the shell alike (round 73
  checked only `boc chat --fork --upto`); a full fork
  copies verbatim. Recorded usage is never copied (no double-counted
  tokens/cost), undo snapshots do not carry over, and a worktree
  fork shares the original's checkout. The CLI form is
  `boc sessions fork <id-or-unique-prefix> [--upto <n>] [--title …]`
  (prefix resolution is core `resolve_id`: ≥4 chars, ambiguous
  prefixes error rather than guess).
- Interface zoom (round 184): `/zoom
  [status|in|out|reset|<percent>]`,
  Ctrl/Cmd+= / - / 0, palette Zoom
  in/out/reset/status and Settings →
  Appearance controls scale the whole
  window 75–200% (`parseZoomSlash`/
  `zoomStatusText`/`runZoomSlash`/
  `applyZoom`, one shared runner; bare
  only reports, steps are 10 points, an
  exact whole percent sets it, limits
  and already-set are named, refusals
  never repeat the argument). The root
  CSS zoom factor does the scaling;
  `theme-init.js` resolves the validated
  `boc.zoom` before first paint and
  `--ui-zoom` divides every vh/vw length
  so a zoomed window still fits the
  viewport. Display only — nothing sent,
  stored in a session or changed in the
  project — so every verb acts mid-turn
  and beside a permission prompt without
  answering it; DEMO persists nothing.
- Line wrap (round 185): `/wrap
  [status|on|off|toggle]`, Alt+Z, palette
  Toggle/On/Off/status, Settings →
  Appearance and the diff pane's Wrap
  button share one preference
  (`parseWrapSlash`/`wrapStatusText`/
  `runWrapSlash`/`applyWrapLines`, one
  shared runner; bare only reports,
  on/off explicit, already-set named,
  refusals never repeat the argument).
  `html[data-wrap-lines="on"]` CSS wraps
  transcript code blocks, the diff pane
  and per-hunk review — the surfaces that
  scrolled sideways; terminal and
  tool-card output already wrap either
  way. `theme-init.js` resolves
  `boc.wrapLines` before first paint.
  Display only — text, Copy output and
  model input unchanged — so every verb
  acts mid-turn and beside a permission
  prompt without answering it; DEMO
  persists nothing.
- Follow streaming output (round 186):
  `/follow [status|smart|always|never]`,
  palette Smart/Always/Never/status and
  Settings → Appearance share one
  preference (`parseFollowSlash`/
  `followStatusText`/`runFollowSlash`/
  `applyFollowMode`, one shared runner;
  bare only reports, already-set named,
  refusals never repeat the argument).
  `scrollMessages` is the one decision:
  smart (default) is exactly round 97
  (follow near the bottom, New activity
  pill scrolled up), always scrolls on
  every update (choosing it jumps at
  once), never on none; force — the
  reader's own prompt/session/Latest/
  `/jump latest` — jumps in every mode.
  Terminal output keeps its own
  scrolling. Validated `boc.followMode`,
  hand-edited values fall back to smart;
  DEMO persists nothing and starts smart.
  Display only, so every verb acts
  mid-turn and beside a permission prompt
  without answering it.
- Interface density (round 187):
  `/density [status|compact|comfortable|
  spacious|toggle]`, palette Compact/
  Comfortable/Spacious/status and Settings
  → Appearance share one preference
  (`parseDensitySlash`/`densityStatusText`/
  `runDensitySlash`/`applyDensity`, one
  shared runner; bare only reports,
  already-set named, toggle cycles,
  refusals never repeat the argument).
  CSS spacing variables (`--space-*`) are
  the one mechanism: comfortable (default)
  is exactly the old spacing, compact
  tightens and spacious loosens sidebar
  rows, transcript gaps, bubbles, tool
  heads and the composer. Font sizes, line
  heights and terminal/diff spacing never
  move — zoom scales type. Validated
  `boc.density`, resolved by theme-init.js
  before first paint, hand-edited values
  fall back to comfortable; DEMO persists
  nothing and starts comfortable. Display
  only, so every verb acts mid-turn and
  beside a permission prompt without
  answering it.
- Transcript width (round 188):
  `/width [status|narrow|standard|wide|
  full|toggle]`, palette Narrow/Standard/
  Wide/Full/status and Settings →
  Appearance share one preference
  (`parseWidthSlash`/`widthStatusText`/
  `runWidthSlash`/`applyColumnWidth`, one
  shared runner; bare only reports,
  already-set named, toggle cycles,
  refusals never repeat the argument).
  One CSS variable (`--column-width`) is
  the mechanism: standard (default) is
  exactly the old 820px column, narrow
  640px, wide 1100px, full the whole pane
  with side padding kept; messages, tool
  cards (30px inside the column, as
  always), composer and find/task bars
  move together. Font sizes and spacing
  never move, and sidebar/diff/terminal/
  dialog widths keep their own; a window
  narrower than the column caps every
  mode. Validated `boc.transcriptWidth`,
  resolved by theme-init.js before first
  paint, hand-edited values fall back to
  standard; DEMO persists nothing and
  starts standard. Display only, so every
  verb acts mid-turn and beside a
  permission prompt without answering it.
- Motion (round 189):
  `/motion [status|system|reduced|full|
  toggle]`, palette System/Reduced/Full/
  status and Settings → Appearance share
  one preference (`parseMotionSlash`/
  `motionStatusText`/`runMotionSlash`/
  `applyMotionPref`, one shared runner;
  bare only reports, already-set named,
  toggle cycles, refusals never repeat
  the argument). One `html[data-motion]`
  attribute gates the CSS (reduced stills
  everything outright; the OS
  `prefers-reduced-motion` block applies
  unless full overrides it in-app) and
  `reducedMotion()` — pref resolved
  against the OS setting read live, not
  frozen at load — is the one decision
  the smooth-scroll and typewriter-reveal
  paths go through. System (default) is
  exactly the old behaviour; the OS
  setting itself is never changed. Live
  token deltas, the /follow decision and
  terminal/diff never move. Validated
  `boc.motion`, resolved by theme-init.js
  before first paint, hand-edited values
  fall back to system; DEMO persists
  nothing and starts system. Display
  only, so every verb acts mid-turn and
  beside a permission prompt without
  answering it.
- Contrast (round 190):
  `/contrast [status|system|standard|high|
  toggle]`, palette System/Standard/High/
  status and Settings → Appearance share
  one preference (`parseContrastSlash`/
  `contrastStatusText`/`runContrastSlash`/
  `applyContrastPref`, one shared runner;
  bare only reports, already-set named,
  toggle cycles, refusals never repeat
  the argument). `html[data-contrast]`
  holds the preference and
  `data-contrast-effective` the palette
  resolved against the OS
  `prefers-contrast` setting — by
  theme-init.js before first paint, by
  `applyContrastPref` on change, and live
  on OS changes via a matchMedia listener.
  System (default) follows the OS (no OS
  request = exactly the old palette);
  standard/high override it in-app only,
  the OS setting itself never changed.
  High is one stronger variable palette
  per theme plus a 3px focus outline,
  asserted ≥ 7:1 for text/muted/faint and
  stronger than standard by ratio tests.
  Theme choice, font sizes/layout,
  terminal-program colours and
  forced-colors never move. Validated
  `boc.contrast`, hand-edited values fall
  back to system; DEMO persists nothing
  and starts system. Display only, so
  every verb acts mid-turn and beside a
  permission prompt without answering it.
- Design system (round 197): the
  shell was rebuilt to an approved
  mockup composition + final theme
  target after the old screenshots were
  called "vibe coded". Tokens live at
  the top of `ui/styles.css` (near-black
  `#0a0a0b` dark panels, black
  `--sidebar-bg`, neutral grays,
  hairline borders, one blue accent for
  primary/focus/live state, 6/8px
  radius; light theme warm-neutral with
  near-black primary; high-contrast
  palettes unchanged in intent).
  Composition: plain sidebar rows
  (project/worktrees are sections, not
  boxes; active session accent bar;
  session actions overlay on
  hover/focus; real Search/Settings
  quick rows only — no faked Pull
  requests/Automations), ghost top-bar
  actions, right-aligned user bubble,
  bordered tool rows, one composer
  control row (model chip, Plan/Build
  pill, attach/voice/Send) over a quiet
  hint line, file-row changes panel
  over the same diff/hunk-review data
  (no commit/PR controls — not wired,
  not faked), settings section nav rail
  (`data-settings-nav` buttons +
  `markSettingsNav` in app.js: scroll
  and mark only), plain palette rows.
  Narrow (≤900px) the changes panel
  overlays the chat. All preferences,
  Arabic/RTL and shortcuts preserved;
  design contract asserted in
  `tests/ui/design-audit.test.mjs`
  (tokens, no gradients/glass, nav,
  composer row). Before/after pairs:
  `docs/screenshots/design-before-*.png`
  → `design-after-*.png` (DEMO mock).
- Composer autocomplete (round 196):
  `/autocomplete [status|system|on|off|toggle]`,
  palette System/On/Off/status and
  Settings → Appearance share one
  preference (`parseAutocompleteSlash`/
  `autocompleteStatusText`/
  `runAutocompleteSlash`/
  `applyAutocomplete`, one shared
  runner; bare only reports,
  already-set named, toggle cycles
  system, on, off, refusals never
  repeat the argument).
  `applyAutocomplete` is the mechanism:
  system (default) removes the
  composer's `autocomplete` attribute
  — exactly the old markup, platform
  decides — on sets it `on`, off sets
  it `off`. Composer only; terminal,
  find bar, palette and key fields keep
  their own setting, and the app's own
  slash-command and @file menus are
  separate. Some engines ignore
  `autocomplete` on a textarea
  entirely; changing the setting never
  deletes history already saved, and
  text already typed/sent is untouched
  — status says so. Validated
  `boc.autocomplete`, hand-edited
  values fall back to system, resolved
  before first paint (dataset; the
  attribute itself is applied at init,
  the element does not exist in
  <head>); DEMO persists nothing and
  starts at system. Composer only, so
  every verb acts mid-turn and beside
  a permission prompt without
  answering it.
- Blockquotes (round 204):
  `renderMarkdown` groups
  consecutive quote lines (up to
  three leading spaces, ">",
  optional single space) into one
  <blockquote>; soft-wrapped
  lines join with a space, a
  blank quote line starts a new
  paragraph inside, and inline
  code, bold and http(s) links
  work inside. One level only
  (nested ">>" keeps its second
  ">" literal), headings, lists
  and fences inside a quote are
  not parsed, a non-quote line
  ends the quote (no lazy
  continuation), four leading
  spaces or a mid-line ">" is not
  a quote, a ">" in fenced code
  stays code, raw HTML stays
  escaped, a lone ">" renders
  nothing, own prompts stay plain
  text. CSS is a 2px
  inline-start rule in
  --border-strong with muted
  text (logical properties, so
  RTL flips it) and the
  /paragraph gap inside and
  below unless the quote ends the
  message. Display only — stored
  text, Copy and the model
  payload unchanged; streaming
  stays plain until completion.
  Round 197's near-black
  theme/composition untouched.
- Heading size (round 203):
  `/headings [status|standard|
  large|xlarge|toggle]`, palette
  Standard/Large/Extra large/
  status and Settings →
  Appearance share one preference
  (`parseHeadingsSlash`/
  `headingsStatusText`/
  `runHeadingsSlash`/
  `applyHeadings`, one shared
  runner; bare only reports,
  already-set named, toggle cycles
  standard, large, xlarge,
  refusals never repeat the
  argument). CSS variables keyed
  off `html[data-headings]` are
  the mechanism: standard
  (default) is both heading
  levels at 100% of the reading
  text size — exactly the old
  rendering, hierarchy by weight
  only — large is top-level
  (#/## -> h3) 118% and
  sub-level (###/#### -> h4)
  108%, xlarge 135% / 118%;
  deeper than #### is not
  rendered as a heading, and
  body text, thinking text, own
  prompts, composer, sidebar, top
  bar, tool cards, diff,
  terminal, palette and Settings
  keep their sizes (`/fontsize`
  sets the base size this scales,
  `/paragraph` gaps paragraphs,
  not headings), heading margins,
  weight and face unmoved.
  Display only — text, Copy and
  the model payload unchanged,
  larger scale can rewrap a long
  heading and move scroll —
  status says so. Validated
  `boc.headings`, hand-edited
  values fall back to standard,
  resolved before first paint;
  DEMO persists nothing and
  starts at standard. Every verb
  acts mid-turn and beside a
  permission prompt without
  answering it. Round 197's
  near-black theme/composition is
  untouched (standard = old
  sizes).
- Paragraph spacing (round 201):
  `/paragraph [status|compact|
  standard|relaxed|toggle]`,
  palette Compact/Standard/
  Relaxed/status and Settings →
  Appearance share one preference
  (`parseParagraphSlash`/
  `paragraphStatusText`/
  `runParagraphSlash`/
  `applyParagraphSpacing`, one
  shared runner; bare only
  reports, already-set named,
  toggle cycles compact,
  standard, relaxed, refusals
  never repeat the argument). A
  CSS variable keyed off
  `html[data-paragraph-spacing]`
  is the mechanism: standard
  (default) is the 10px gap after
  each transcript paragraph and
  list — exactly the old margin —
  compact 5px, relaxed 18px;
  headings, code blocks, thinking
  text, composer, sidebar, top
  bar, tool cards, diff, terminal,
  palette and Settings keep their
  margins (`/lineheight` spaces
  lines within a paragraph,
  `/density` respaces chrome),
  and the last paragraph of a
  message still carries no bottom
  margin. Display only — text,
  Copy and the model payload
  unchanged, taller gap lengthens
  the transcript and can move
  scroll — status says so.
  Validated `boc.paragraphSpacing`,
  hand-edited values fall back to
  standard, resolved before first
  paint; DEMO persists nothing and
  starts at standard. Every verb
  acts mid-turn and beside a
  permission prompt without
  answering it. Round 197's
  near-black theme/composition is
  untouched (standard = old gap).
- Reading font (round 200):
  `/font [status|sans|serif|mono|
  toggle]`, palette Sans/Serif/
  Mono/status and Settings →
  Appearance share one preference
  (`parseFontSlash`/
  `fontStatusText`/`runFontSlash`/
  `applyReadingFont`, one shared
  runner; bare only reports,
  already-set named, toggle cycles
  sans, serif, mono, refusals
  never repeat the argument). A
  CSS variable keyed off
  `html[data-reading-font]` is the
  mechanism: sans (default) is
  the stack the app always had —
  exactly the old face — serif a
  system serif stack, mono the
  code monospace stack, for the
  transcript body, thinking text
  and the composer; code keeps
  its monospace face and sidebar,
  top bar, tool cards, diff,
  terminal, palette and Settings
  keep theirs (`/fontsize` sizes
  text, `/lineheight` spaces its
  lines). System font stacks only
  — nothing downloaded, exact face
  is the OS's, missing glyphs fall
  back per character. Display only
  — text, Copy and the model
  payload unchanged, wider face
  can rewrap and move scroll —
  status says so. Validated
  `boc.readingFont`, hand-edited
  values fall back to sans,
  resolved before first paint;
  DEMO persists nothing and starts
  at sans. Every verb acts
  mid-turn and beside a permission
  prompt without answering it.
  Round 197's near-black
  theme/composition is untouched
  (sans = old face). Same round:
  Experiential Labs promo wording
  corrected to "currently extended
  to Friday 2026-12-18 unless
  Experiential extends it again;
  busy-provider refusals/429s can
  occur" wherever current copy
  said no published end date;
  preset guards unchanged.
- Reading line height (round 199):
  `/lineheight [status|compact|
  standard|relaxed|toggle]`, palette
  Compact/Standard/Relaxed/status
  and Settings → Appearance share
  one preference
  (`parseLineHeightSlash`/
  `lineHeightStatusText`/
  `runLineHeightSlash`/
  `applyLineHeight`, one shared
  runner; bare only reports,
  already-set named, toggle cycles
  compact, standard, relaxed,
  refusals never repeat the
  argument). CSS variables keyed
  off `html[data-line-height]` are
  the mechanism: standard (default)
  is 1.65 message line height and
  1.55 code/composer — exactly the
  old spacing — compact 1.45/1.4,
  relaxed 1.9/1.75, for the
  transcript body, transcript code
  (blocks, line-number gutter) and
  the composer, plus explicit
  compact/relaxed thinking rules
  (standard sets none, so inherited
  spacing is untouched); font
  sizes, sidebar, top bar, tool
  cards, diff, terminal, palette
  and Settings keep their spacing
  (`/density` respaces chrome,
  `/fontsize` sizes text). Display
  only — text, Copy and the model
  payload unchanged, paragraph
  margins unmoved, taller spacing
  lengthens the transcript and can
  move scroll — status says so.
  Validated `boc.lineHeight`,
  hand-edited values fall back to
  standard, resolved before first
  paint; DEMO persists nothing and
  starts at standard. Every verb
  acts mid-turn and beside a
  permission prompt without
  answering it. Round 197's
  near-black theme/composition is
  untouched (standard = old
  spacing).
- Reading font size (round 198):
  `/fontsize [status|small|standard|
  large|xlarge|toggle]`, palette
  Small/Standard/Large/Extra
  large/status and Settings →
  Appearance share one preference
  (`parseFontSizeSlash`/
  `fontSizeStatusText`/
  `runFontSizeSlash`/`applyFontSize`,
  one shared runner; bare only
  reports, already-set named, toggle
  cycles small, standard, large,
  xlarge, refusals never repeat the
  argument). CSS variables keyed off
  `html[data-font-size]` are the
  mechanism: standard (default) is
  14px message/composer text and
  12.5px code — exactly the old
  sizes — small 13/11.5px, large
  15.5/13.5px, xlarge 17/15px, for
  the transcript body, thinking
  text, transcript code (inline,
  blocks, line-number gutter) and
  the composer only; sidebar, top
  bar, tool cards, diff, terminal,
  palette and Settings keep their
  sizes (`/zoom` scales everything).
  Display only — text, Copy and the
  model payload unchanged, larger
  sizes can rewrap and move scroll
  — status says so. Validated
  `boc.fontSize`, hand-edited values
  fall back to standard, resolved
  before first paint; DEMO persists
  nothing and starts at standard.
  Every verb acts mid-turn and
  beside a permission prompt without
  answering it. Round 197's
  near-black theme/composition is
  untouched (standard = old sizes).
- Composer autocorrect (round 195):
  `/autocorrect [status|system|on|off|toggle]`,
  palette System/On/Off/status and
  Settings → Appearance share one
  preference (`parseAutocorrectSlash`/
  `autocorrectStatusText`/
  `runAutocorrectSlash`/
  `applyAutocorrect`, one shared
  runner; bare only reports,
  already-set named, toggle cycles
  system, on, off, refusals never
  repeat the argument).
  `applyAutocorrect` is the mechanism:
  system (default) removes the
  composer's `autocorrect` and
  `autocapitalize` attributes —
  exactly the old markup, platform
  decides — on sets them
  `on`/`sentences`, off sets them
  `off`/`none`. Composer only;
  terminal, find bar, palette and key
  fields are unchanged, and
  `/spellcheck` is separate. The
  `autocorrect` attribute is
  non-standard and some engines and
  desktop keyboards ignore it; this
  app itself never rewrites text,
  changing the setting never undoes a
  correction already made, and text
  already typed/sent is untouched —
  status says so. Validated
  `boc.autocorrect`, hand-edited
  values fall back to system, resolved
  before first paint (dataset; the
  attributes themselves are applied at
  init, the element does not exist in
  <head>); DEMO persists nothing and
  starts at system. Composer only, so
  every verb acts mid-turn and beside
  a permission prompt without
  answering it.
- Composer spellcheck (round 194):
  `/spellcheck [status|system|on|off|toggle]`,
  palette System/On/Off/status and
  Settings → Appearance share one
  preference (`parseSpellcheckSlash`/
  `spellcheckStatusText`/
  `runSpellcheckSlash`/
  `applySpellcheck`, one shared runner;
  bare only reports, already-set named,
  toggle cycles system, on, off,
  refusals never repeat the argument).
  `applySpellcheck` is the mechanism:
  system (default) removes the
  composer's `spellcheck` attribute —
  exactly the old markup, platform
  decides — on sets it `true`, off sets
  it `false`. Composer only; terminal,
  find bar, palette and key fields keep
  `spellcheck=false`. The dictionary is
  the platform's and nothing is
  corrected, so text typed/sent is
  unchanged and recheck timing for
  already-typed text is stated as the
  platform's. Validated
  `boc.spellcheck`, hand-edited values
  fall back to system, resolved before
  first paint (dataset; the attribute
  itself is applied at init, the element
  does not exist in <head>); DEMO
  persists nothing and starts at
  system. Display only, so every verb
  acts mid-turn and beside a permission
  prompt without answering it.
- Tab size (round 193):
  `/tabsize [status|2|4|8|toggle]`,
  palette 2/4/8/status and Settings →
  Appearance share one preference
  (`parseTabSizeSlash`/
  `tabSizeStatusText`/`runTabSizeSlash`/
  `applyTabSize`, one shared runner;
  bare only reports, already-set named,
  toggle cycles 2, 4, 8, refusals never
  repeat the argument). One CSS rule
  per width under `html[data-tab-size]`
  restyles every code surface already on
  screen (transcript code blocks, prompt
  bubbles and reasoning, diff pane and
  hunk review, tool-card output,
  terminal, composer). 8 (default) is
  the browser tab width, exactly the old
  rendering; display only, the tab
  characters are never rewritten so
  Copy/selection/exports/files keep real
  tabs, and tab-stop alignment is
  stated. Validated `boc.tabSize`,
  hand-edited values fall back to 8,
  resolved before first paint; DEMO
  persists nothing and starts at 8.
  Display only, so every verb acts
  mid-turn and beside a permission
  prompt without answering it.
- Line numbers (round 192):
  `/linenumbers [status|on|off|toggle]`,
  palette On/Off/status and Settings →
  Appearance share one preference
  (`parseLineNumbersSlash`/
  `lineNumbersStatusText`/
  `runLineNumbersSlash`/
  `applyLineNumbers`, one shared runner;
  bare only reports, already-set named,
  toggle flips, refusals never repeat the
  argument). `renderMarkdown` always
  renders a `.code-gutter` beside the
  code `<pre>` (never inside it,
  `codeGutterText` counts logical lines,
  aria-hidden, unselectable); CSS shows it
  only under
  `html[data-line-numbers="on"]`, so
  toggling restyles blocks already on
  screen and Copy/selection/find (gutter
  excluded from the find walker) never
  include the numbers. Off (default) is
  exactly the old rendering. Transcript
  code blocks only: diff/hunk review keep
  their old/new numbers, tool cards and
  terminal gain none, and `/wrap` wrapped
  rows break row-for-row alignment (later
  numbers count logical lines). Validated
  `boc.lineNumbers`, hand-edited values
  fall back to off, resolved before first
  paint; DEMO persists nothing and starts
  off. Display only, so every verb acts
  mid-turn and beside a permission prompt
  without answering it.
- Send key (round 191):
  `/sendkey [status|enter|ctrl-enter|
  toggle]`, palette Enter/Ctrl+Enter/
  status and Settings → Appearance share
  one preference (`parseSendKeySlash`/
  `sendKeyStatusText`/`runSendKeySlash`/
  `applySendKey`, one shared runner; bare
  only reports, already-set named, toggle
  flips, refusals never repeat the
  argument). One pure decision
  (`sendKeyDecision`) maps a composer
  keydown to send/newline/ignore: enter
  (default) is exactly the old mapping,
  ctrl-enter leaves plain Enter to the
  textarea and only Ctrl/Cmd+Enter
  submits, Shift+Enter is a new line in
  both, and an IME composition Enter is
  ignored in both (it used to send). The
  composer hint, queueing hint included,
  names the key in force via
  `refreshComposerHint`, re-applied on
  locale change. Composer only: the
  Send/Queue button, slash/@mention menu
  picking and terminal/find/palette Enter
  never move. Validated `boc.sendKey`,
  hand-edited values fall back to enter;
  DEMO persists nothing and starts enter.
  Changing it sends/stores/changes
  nothing, so every verb acts mid-turn
  and beside a permission prompt without
  answering it.
- Shell slash (round 183): `/shell
  [status|<command>]` (also `report`;
  palette Run a shell command… / Shell
  status) makes the slash form of the
  round-86 `!shell` escape local instead
  of a billed prompt (`parseShellSlash`/
  `shellStatusText`/`runShellSlash`, pure
  parser+report; only exact single words
  are verbs, `-- status` runs that word
  as a command, bare refuses). A command
  delegates to the existing
  `runShellEscape`/`run_shell_escape`
  backend — no new core surface, same
  non-interactive 120s/20000-char limits,
  not sandboxed. Status reads
  turnInFlight/sending/permission/queue
  state already here, running, sending
  and contacting nothing; it acts
  mid-turn as a labelled snapshot while
  a command waits with its text kept.
- Stop status (round 182): `/stop [status]`
  (also `report`; palette Stop status)
  makes the remaining built-in reportable
  — bare `/stop` acted mid-turn since
  round 103, but `/stop status` refused
  (`parseStopSlash`/`stopStatusText`/
  `runStopSlash`, pure parser+report; only
  exact single words are verbs, any other
  word refuses unrepeated). Status reads
  turnInFlight/sending/stopRequested,
  queue and permission state already here,
  stopping, sending and contacting
  nothing; bare keeps `stopTurn`
  semantics. The mid-turn report is a
  labelled snapshot; beside a permission
  prompt status acts and does not answer
  it.
- Plan/build status mid-turn (round 181):
  `/plan status` / `/build status` (also
  `report`; palette Plan/Build mode status)
  make the last two built-ins reportable
  mid-turn — switch-and-send existed, but
  `/plan status` sent that word as a prompt
  and every typed form refused while a turn
  ran (`parsePlanBuildSlash`/
  `planBuildStatusText`/`runPlanBuildSlash`,
  pure parser+report; only exact single
  words are verbs, `-- status` sends the
  word, a lone `--` refuses). Status reads
  the mode in force only, changing and
  sending nothing; bare switches the next
  turn mid-turn; a prompt queues under its
  mode mid-turn (`queuePrompt(text, mode)`
  captures it on the entry only) and
  switches-and-sends idle. The mid-turn
  report is a labelled snapshot; beside a
  permission prompt status/bare act and a
  prompt waits.
- Help status mid-turn (round 180):
  `/help status` (also `report`; palette
  Help status, plus Find a command…)
  makes the command palette reportable
  mid-turn — opening it existed (round
  120) and Ctrl+P already opened it beside
  a running turn, but every typed form
  refused while a turn ran
  (`parseHelpSlash`/`helpStatusText`/
  `runHelpSlash`, pure parser+report; only
  exact single words are verbs, `-- status`
  filters by the word, `--locked` stays a
  filter word, `/` lists slash commands).
  Status reads the palette's open state,
  the box filter's length only, the shown
  entry count, and the built-in/loaded-
  custom command counts, opening and
  running nothing, refreshing nothing and
  contacting no backend. The mid-turn
  report is a labelled snapshot;
  opening/filtering itself also acts
  mid-turn, as Ctrl+P already could —
  filtering runs nothing, picking an entry
  is still the act with that entry's own
  guards — while opening waits beside a
  permission prompt, in `queueSubmit` and
  in the runner, so focus cannot move away
  from it.
- Search status mid-turn (round 179):
  `/search status` (also `report`; palette
  Search status, plus Search all sessions
  for…) makes session search reportable
  mid-turn — searching existed (round 113),
  but every typed form refused while a turn
  ran (`parseSearchSlash`/`searchStatusText`/
  `runSearchSlash`, pure parser+report; only
  exact single words are verbs, `-- status`
  searches the word, `--locked` stays a
  query word). Status reads the
  `search_sessions` capability state
  (answered/unavailable/not probed), the
  box query's length only, and the shown
  hit count, searching and opening nothing
  and contacting no backend. The mid-turn
  report is a labelled snapshot; searching
  itself also acts mid-turn, read-only,
  while opening a hit still waits (it
  switches sessions) and searching waits
  beside a permission prompt — in
  `queueSubmit` and in the runner, so the
  palette cannot move focus away.
- Setup status mid-turn (round 178):
  `/setup status` (also `report`; aliases
  `/wizard` `/onboarding`; palette Setup
  wizard status, plus Run setup wizard)
  makes the setup wizard reportable mid-turn
  — opening it existed (round 132), but
  every typed form refused while a turn ran
  (`parseSetupSlash`/`setupStatusText`/
  `runSetupSlash`, pure parser+report; only
  exact single words are verbs, other
  arguments refuse unrepeated). Status reads
  the `boc.onboarded` flag and the modal's
  open/step state only and opens nothing:
  marked-done (or storage unavailable, which
  the flag cannot tell apart), open at which
  step, and what bare `/setup` would open;
  it does not say whether a key or folder is
  configured (the flag only records a
  skip/finish) and reads no key. The
  mid-turn report is a labelled snapshot;
  opening still waits — in `queueSubmit` and
  in the runner, so the palette cannot slip
  it in — because its key and folder steps
  act on this session.
- Update status mid-turn (round 177):
  `/update status` (also `report`, `show` and
  bare; alias `/updates`; palette Update
  status, plus Check for updates) makes the
  cached update verdict reportable mid-turn —
  reporting it existed (round 131, check-only
  stub), but every typed form refused while a
  turn ran (`parseUpdateSlash`/
  `updateStatusText`/`runUpdateSlash`, pure
  parser+report; only exact single words are
  verbs, other arguments refuse unrepeated).
  Status reads `state.updateLastCheck` only
  and contacts nothing: not-checked-yet and
  not-configured are never dressed as up to
  date, verdicts stay per-manifest, whether
  this build can check at all is reported
  unprobed/absent honestly
  (`check_for_updates` probed on first check),
  and the manifest URL/release notes are not
  repeated. The mid-turn report is a labelled
  snapshot of the cached verdict; `check`
  still waits — in `queueSubmit` and in the
  runner, so the palette cannot slip one in —
  because it opens Settings and may contact
  the configured manifest (at most one HTTPS
  request, none unconfigured). No install
  verb exists; nothing downloads or installs.
- Init status mid-turn (round 176):
  `/init status` (also `report`; palette Init
  status, plus Draft starter AGENTS.md) makes
  what bare `/init` would do reportable mid-turn
  — drafting a starter AGENTS.md existed (round
  85, core `plan_init`/`write_init`), but every
  typed form refused while a turn ran
  (`parseInitSlash`/`initStatusText`/
  `runInitSlash`, pure parser+report; only exact
  single words are verbs, other arguments refuse
  unrepeated). Status reads the loaded
  project-context listing only, scans/writes
  nothing and contacts no model: the folder
  (this session's binding named; the shell's
  current folder not read, so not named), the
  deterministic local scan and create-new-only
  refusal (existing AGENTS.md, shadowed
  CLAUDE.md, symlinked AGENTS.md never followed;
  no app `--force`, that is `boc init`), the
  loaded instruction files by scope with a
  project-root file named by basename only, and
  whether this build can draft at all
  (`init_project_instructions` probed on first
  draft, an unprobed shell reported as
  unprobed). Status acts immediately mid-turn as
  a labelled snapshot (queued prompts
  unaffected); drafting waits. The listing may
  be stale and a loader-skipped file would still
  make the bare scan refuse, so the scan stays
  authoritative.
- New session status mid-turn (round 175):
  `/new status` (also `report`, or `/clear
  status`; palette New session status) makes
  what a new session would start with and leave
  behind reportable mid-turn — named sessions
  existed (round 115), but every typed form
  refused while a turn ran (`parseNewSlash`/
  `newStatusText`/`runNewSlash`, pure
  parser+report; only exact single words are
  verbs, `-- status` still titles it "status",
  other titles unchanged). Status reads loaded
  state only, creates/switches nothing and
  contacts no model: the empty session and its
  default title, the folder (a picked folder
  waiting for the next session named; the
  shell's current folder not read, so not
  named), the model/mode/variant selection in
  force when it runs, nothing copied
  (transcript, task list, recorded usage,
  pin/archive, worktree), this session staying
  untouched with its draft/staged images, and
  whether this build can create at all
  (`create_session` probed on first create, an
  unprobed shell reported as unprobed). Status
  acts immediately mid-turn as a labelled
  snapshot (queued prompts unaffected, staying
  bound here); creating waits, and refuses
  beside an open sidebar rename.
- Edit status mid-turn (round 174):
  `/edit status [prompt <n>]` (also `report`, or
  `/edit prompt <n> status`; palette Edit status)
  makes what saving an edit would discard
  reportable mid-turn — editing existed (round
  142), but every typed form refused while a turn
  ran (`parseEditSlash`/`editStatusText`/
  `runEditSlash`, pure parser+report; only exact
  status shapes are verbs, other words refuse
  unrepeated). Status reads the stored messages
  only (`list_messages`), opens/discards nothing
  and contacts no model: the named prompt (bare
  status = latest; `/jump` numbering, compaction
  summaries excluded), the tail after it counted
  by kind with later prompts named, prompt
  length/image count (text never repeated; empty
  replacement allowed only with images), staged
  images staying staged, the model/mode/variant
  selection in force when it runs, custom-command
  re-expansion and `@mention` re-reads,
  validation-before-discard vs a provider
  failure leaving the old reply gone, and what
  discarding does not undo (file edits, commands,
  recorded usage, task list); an unprobed
  `edit_message` is reported as unprobed. Status
  acts immediately mid-turn as a labelled
  snapshot (queued prompts unaffected, not
  counted, staying bound here); opening the
  editor waits.
- Retry status mid-turn (round 173):
  `/retry [status]` (also `report`; palette
  Retry status) makes what a retry would discard
  and re-run reportable mid-turn — retrying
  existed (round 93), but every typed form
  refused while a turn ran
  (`parseRetrySlash`/`retryStatusText`/
  `runRetrySlash`, pure parser+report; exact
  single words only, other words refuse
  unrepeated and point at `/edit`). Status reads
  the stored messages only (`list_messages`),
  discards nothing and contacts no model: the
  latest real prompt (`/jump` numbering,
  compaction summaries excluded, matching core
  `last_user_message_index`), the tail after it
  counted by kind, prompt length/image count
  (text never repeated), staged images staying
  staged, the model/mode/variant selection in
  force when it runs, custom-command
  re-expansion and `@mention` re-reads,
  validation-before-discard vs a provider
  failure leaving the old reply gone, and what
  discarding does not undo (file edits, commands,
  recorded usage, task list); an unprobed
  `regenerate_message` is reported as unprobed.
  Status acts immediately mid-turn as a labelled
  snapshot (queued prompts unaffected, not
  counted, staying bound here); bare `/retry`
  waits, and an open prompt editor refuses it.
- Rename status mid-turn (round 172):
  `/rename [status|<title>]` (also `report`;
  palette Rename status) makes the loaded title
  and the rename rules reportable mid-turn —
  renaming existed (round 93), but every typed
  form refused while a turn ran
  (`parseRenameSlash`/`renameStatusText`/
  `runRenameSlash`, pure parser+report; exact
  single words only, `-- status` titles it
  "status", validation mirrors core
  `validate_session_title`). Status reads the
  loaded title only, fetches and changes nothing,
  states the organisation-only rules (no sidebar
  reorder, no stale-session inactivity-clock
  reset, messages/task list/usage/project/
  worktree untouched, session stays open) and
  reports an unprobed `rename_session` as
  unprobed. Status and a title both act
  immediately mid-turn (this session stays open;
  queued prompts stay bound by session id, which
  does not change; an open sidebar rename refuses
  a typed rename, a waiting permission prompt is
  not answered).
- Organise status mid-turn (round 171):
  `/pin|unpin|archive|unarchive [status]` (also
  `report`; palette Pin/archive status) makes the
  loaded pin/archive state and what the bare verb
  would do reportable mid-turn — organising
  existed (round 101), but every typed form
  refused while a turn ran
  (`parseOrganiseSlash`/`organiseStatusText`/
  `runOrganiseSlash`, pure parser+report; bare
  forms unchanged explicit set, other words
  refuse unrepeated). Status reads loaded state
  only, fetches and changes nothing, states the
  unarchive/unpin/switch/next-session/Archived-
  section rules and loaded counts, and reports an
  unprobed `set_session_pinned`/
  `set_session_archived` as unprobed. Status and
  bare pin/unpin/unarchive act immediately
  mid-turn (this session stays open; queued
  prompts unaffected, staying bound here, never
  dropped by organising); bare `/archive` waits
  with text kept, because it switches to the
  next active session.
- Delete status mid-turn (round 170):
  `/delete [status]` (also `report`; palette
  Delete status) makes what a delete would remove
  reportable mid-turn — deleting existed (round
  102), but every form refused while a turn ran
  (`parseDeleteSlash` status verb/
  `deleteStatusText`/`runDeleteSlash`, pure
  parser+report; bare form unchanged, other words
  refuse unrepeated). Status invokes
  `list_messages` read-only only, opens no
  confirm and deletes nothing, counts stored
  messages/prompts in the `/jump` numbering
  (compaction summaries are not prompts), states
  the task-list/recorded-usage/draft/worktree/
  next-session rules (usage named, not counted —
  status does not fetch it), and reports an
  unprobed `delete_session` as unprobed. Status
  acts immediately mid-turn as a labelled
  snapshot (queued prompts unaffected, not in
  the counts, staying bound to this session);
  deleting waits with text kept, because it would
  pull the session out from under the turn.
- Fork status mid-turn (round 169):
  `/fork [status|title|prompt <n> [title]]` (also
  `report`; palette Fork status) makes what a fork
  would copy reportable mid-turn — forking existed
  (round 93, prompt branching round 141), but every
  form refused while a turn ran (`parseForkSlash`
  status verb/`forkStatusText`/`runForkSlash`, pure
  parser+report; title/prompt forms unchanged).
  Status invokes `list_messages` read-only only,
  creates and opens nothing, counts stored
  messages/prompts in the `/jump` numbering
  (compaction summaries are not prompts), states
  the task-list/usage/pin-archive/worktree rules,
  and reports an unprobed `fork_session` as
  unprobed. Status acts immediately mid-turn as a
  labelled snapshot (queued prompts not copied,
  staying bound to the original); forking waits
  with text kept, because it opens the branch.
- Compact preview mid-turn (round 168):
  `/compact [preview|status|report] [keep <n>]`
  (palette Compact preview) makes the dry-run
  counts reportable mid-turn — preview existed
  (round 144), but every form refused while a turn
  ran (`parseCompactSlash` report alias/
  `compactPreviewText` snapshot clause/
  `runCompactSlash`; bare/keep-only unchanged).
  Preview invokes `compact_session_history` with
  `dryRun: true` only, changes nothing and opens
  no confirm; mid-turn counts are a labelled
  snapshot of the stored history at that moment
  (the running turn may add messages or
  auto-compact; queued prompts are not in them).
  Preview acts immediately mid-turn; applying
  waits with text kept, because it rewrites
  stored history under the running agent.
- Memory status mid-turn (round 167):
  `/remember [status|note]` (also `report`;
  palette Memory status) makes the loaded memory
  files reportable mid-turn — saving existed
  (round 106), but every form refused while a turn
  ran (`parseRememberSlash` status verb/
  `rememberStatusText`/`runRememberSlash`, pure
  parser+report; note forms unchanged). Status
  reports only the project-context listing already
  loaded (scopes, characters, truncation), reads
  nothing from disk, claims no count when
  unloaded, reports an unprobed `add_memory` as
  unprobed, and never repeats note text, previews
  or paths. Status acts immediately mid-turn;
  saving waits with text kept, because a note
  saved then could not join the running turn's
  already-built context; queued prompts are not
  saved to memory.
- Export status mid-turn (round 166):
  `/export [status|markdown|json]` (also `report`;
  palette Export status) makes what an export would
  write reportable mid-turn — the formats existed
  (round 114), but every form refused while a turn
  ran (`parseExportSlash` status verb/
  `exportStatusText`/`runExportSlash`, pure
  parser+report; bare/markdown/json unchanged).
  Status reports the open session and the route
  already known (native dialog, DEMO/older-shell
  download, or unprobed — never claimed), writes
  nothing, fetches no messages and claims no count.
  Status acts immediately mid-turn; bare/markdown/
  json wait with text kept, because exporting then
  would capture the stored transcript while the
  reply is still streaming; queued prompts are not
  in any export.
- Undo-stack status mid-turn (round 165):
  `/undo status` and `/redo status` (also `report`;
  palette Undo/Redo stack status) make the
  captured-edit stack reportable mid-turn — the verbs
  existed (round 121), but every form refused while a
  turn ran (`parseUndoSlash` report alias/
  `undoStatusText` snapshot clause/`runUndoSlash`,
  pure parser+report; bare/count/all unchanged).
  Status only reads `get_undo_state` and changes
  nothing, as a snapshot: the running turn may
  capture more edits (a new edit clears redo), so
  depths can change; queued prompts are unaffected.
  Status acts immediately mid-turn; bare, a count and
  `all` wait with text kept, because undoing or
  redoing under a running agent would fight its
  edits.
- Staged-image management mid-turn (round 164):
  `/attach [status|clear|remove <n>]` (palette Attach
  image… + Staged images status/Clear) makes the
  staged set manageable mid-turn — the verbs existed
  (round 127), but every form refused while a turn
  ran, though a chip's × already worked
  (`parseAttachSlash` report alias/`attachStatusText`
  mid-turn clause/`runAttachSlash`, pure
  parser+report; bare/pick unchanged). Status,
  remove and clear touch only images staged for a
  later send, never the running turn's (captured
  when it was sent); queued prompts are unaffected
  (text only, staged images do not attach to them).
  They act immediately mid-turn; bare/pick waits
  with text kept, because staging then would attach
  to a later send.
- Session library status by typing (round 163):
  `/sessions [status|title-or-id]` (alias `/resume`;
  palette Resume session by name… + Session library
  status) makes the loaded session library reportable
  mid-turn — bare opened search and a name switched
  (round 116), but the library itself was not
  reportable and every form refused while a turn ran
  (`resolveResumeSlash` status verb/
  `sessionsStatusText`/`runSessionsSlash`, pure
  resolver+report; bare/name unchanged). Status
  reports only the sessions already loaded in the
  sidebar list, fetching nothing, searching no
  message bodies and switching nothing; counts are
  as loaded and an empty loaded list is not proof
  none are stored. Status acts immediately mid-turn
  (queued prompts unaffected); bare and a title/id
  wait with text kept.
- Worktree status by typing (round 162):
  `/worktree [status|list|new|open|remove]` (alias
  `/worktrees`; palette List worktrees + Worktree
  status + Open/Remove worktree…) makes the worktree
  listing reportable mid-turn — `status` existed as a
  word (round 125), but it meant list (refresh +
  unhide) and every verb refused while a turn ran
  (`parseWorktreeSlash` status verb/
  `worktreeStatusText`/`runWorktreeSlash`, pure
  parser+report; bare/list/new/open/remove
  unchanged). Status reports only the listing already
  loaded, refreshing nothing, re-reading no git
  state, unhiding nothing and changing nothing; dirty
  counts are as of that listing, so a running turn's
  edits are not in them, and not-listed/errored/
  older-shell are distinct, none proof none exist.
  Status acts immediately mid-turn (queued prompts
  unaffected); list and new/open/remove wait with
  text kept.
- Project folder status by typing (round 161):
  `/project [status|show|pick]` (alias `/folder`;
  palette Show project folder + Project folder status
  + Change project folder…) makes the project-folder
  binding reportable mid-turn — `status` existed as a
  word (round 124), but every verb refused while a
  turn ran (`parseProjectSlash` report verb/
  `projectStatusText` opts/`runProjectSlash`, pure
  parser+report; bare/show/pick unchanged). Status
  reports only the binding already here, checking
  nothing on disk (a moved/deleted folder is not
  verified here), contacting no provider and changing
  nothing; typed paths refuse unrepeated. Status acts
  immediately mid-turn (running turn keeps the folder
  its tools started in; queued prompts capture no
  folder and root in the session folder in force when
  they send); pick/change wait with text kept.
- Interface language status by typing (round 160):
  `/language [status|en|ar]` (alias `/lang`; palette
  Interface language status + per-language entries)
  makes the interface language reportable and
  switchable mid-turn — bare `/language` reported it,
  but there was no status verb, an unknown word was
  echoed back, and it refused while a turn ran
  (`parseLanguageSlash` status verb/
  `languageStatusText`/`runLanguageSlash`, pure
  parser+report; bare/locales unchanged). Status
  reports only the choice already here, reading no
  config file, contacting no provider, translating
  no transcript and changing nothing; English/Arabic
  are the only two, chrome only, code/diff/terminal
  stay LTR. Every verb acts immediately mid-turn
  (running turn, prompt and reply language untouched;
  queued prompts are not translated and send exactly
  as typed); unknown words refuse unrepeated,
  rtl/ltr refuse as directions.
- Reasoning effort status by typing (round 159):
  `/variant [status|level|default]` (alias `/effort`;
  palette Reasoning effort status + per-level entries)
  makes the reasoning-effort choice reportable and
  switchable mid-turn — bare `/variant` reported it,
  but there was no status verb, an unknown word was
  echoed back, and it refused while a turn ran
  (`parseVariantSlash` status verb/`variantStatusText`/
  `runVariantSlash`, pure parser+report; bare/levels/
  default unchanged). Status reports only the UI
  choice already here, reading no config file (so
  Default cannot name a configured level, never
  guessed), contacting no provider and changing
  nothing; Experiential Labs levels are low/high/max
  only, never mapped. Every verb acts immediately
  mid-turn (running turn keeps its effort; queued
  prompts capture no effort and use the choice at
  send time); unknown words refuse unrepeated.
- Model status by typing (round 158): `/model
  [status|name|id]` (alias `/models`; palette Switch
  model by name… + Model status) makes the model
  selection reportable and switchable mid-turn —
  `/model` could switch by typing, but asking which
  model is selected, whether it is real or an
  add-a-key placeholder, and what limits are known
  meant reading the footer picker by eye, and it
  refused to queue while a turn ran
  (`resolveModelSlash` status verb/`modelStatusText`/
  `runModelSlash`, pure parser+report; bare still
  opens the picker, a name/id still switches). Status
  reports the selection already loaded (provider,
  free/not-marked-free, known limits only,
  listed/placeholder counts, reasoning effort),
  fetching/contacting/checking/changing nothing;
  unknown limits/pricing are never guessed. Status
  and a named switch act immediately mid-turn (running
  turn keeps its model; queued prompts capture no
  model and use the selection at send time), bare
  waits; the shared `selectModel` refuses placeholders
  for every surface, palette included.
- Provider key status by typing (round 157):
  `/connect [status|provider|mcp]` (palette Connect a
  provider… + Provider key status) makes provider key
  presence reportable instead of refusing to queue
  mid-turn — `/connect` could open a key field, but
  asking which providers have a usable key meant
  opening Settings, which reloads every section and
  rebuilds the key fields, discarding typed-but-unsaved
  keys, and reading saved badges by eye
  (`parseConnectSlash`/`connectStatusText`/
  `runConnectSlash`, pure parser+report; bare/a
  provider/`mcp` still open exactly as before). Status
  asks the local backend for presence only
  (`list_api_key_status` ids, plus
  `get_custom_provider` booleans for the custom
  endpoint the named list does not cover; URL/model
  never report inputs), counts typed-but-unsaved fields
  by presence only and leaves them in place. No key
  value is read back or repeated, presence is not proof
  a provider will accept the key, no provider is
  contacted, an older shell is unavailable not
  no-key-saved; status acts immediately mid-turn,
  bare/a provider/mcp wait.
- Usage status by typing (round 156): `/usage
  [status|show|hide|close]` (alias `/cost`; palette
  Token usage & cost + Usage status) makes token
  usage/cost reportable instead of refusing to queue
  mid-turn — bare opened the panel and every argument
  refused, so asking what a long turn had cost so far
  meant opening it (which refreshes the summary) and
  reading the cards by eye (`parseUsageSlash`/
  `usageStatusText`/`runUsageSlash`, pure
  parser+report; bare still opens and refreshes).
  Status reports open/hidden, the loaded session and
  all-session totals, model/recent counts and
  unknown-pricing calls. Status only reports: nothing
  opened, closed, refreshed or changed, a never-loaded
  summary is reported as exactly that, not as proof no
  usage is recorded, an older shell without
  `get_usage_summary` is unavailable, not empty, a
  step still running is not in the numbers until it is
  recorded and the panel refreshes, and cost sums
  known-pricing calls only; hiding changes no recorded
  usage; status/hide act immediately mid-turn in
  `queueSubmit` like `/settings status`, bare/show
  open the modal and wait with text kept; exact single
  words only are verbs, an unknown word refuses
  unrepeated; DEMO mock usage, labelled.
- Settings status by typing (round 155): `/settings
  [status|show|hide|close|section]` (palette Open
  settings + Settings status) makes Settings reportable
  instead of refusing to queue mid-turn — opening at a
  section existed since round 110, but there was no
  status, so asking whether it is open, which sections
  exist, or whether a typed API key is still unsaved
  meant opening it (which reloads every section and
  rebuilds the key fields, discarding typed-but-unsaved
  keys) and reading by eye (`parseSettingsSlash`/
  `settingsStatusText`/`runSettingsSlash`, pure
  parser+report; bare still opens as left, a section
  still opens scrolled there). Status reports
  open/hidden, the 11 sections, and the count of
  API-key fields holding typed-but-unsaved text by
  presence only, repeating no value. Status only
  reports: nothing opened, closed, reloaded or changed;
  hiding changes no setting and names the
  discard-on-reopen for typed-but-unsaved keys;
  status/hide act immediately mid-turn in `queueSubmit`
  like `/permissions status`, bare/show/a section open
  the modal and wait with text kept; exact single words
  only are verbs, an unknown section refuses
  unrepeated; DEMO mock settings, labelled.
- Permission rules status by typing (round 154):
  `/permissions [status|show|hide|close]` (palette
  Permission rules + Permission rules status) makes the
  permission rules reportable instead of refusing to
  queue mid-turn — bare opened Settings at the rules
  since round 110, but there was no status, so asking
  how many always-allow rules are in force meant opening
  Settings (which reloads the rules) and reading the list
  by eye (`parsePermissionsSlash`/
  `permissionsStatusText`/`runPermissionsSlash`, pure
  parser+report; bare still opens at the rules). Status
  counts allow/ask/deny, custom (custom allows named),
  built-in defaults and pattern-scoped rules in the list
  already loaded, and repeats no rule pattern or file
  path. Status only reports: nothing opened, closed,
  reloaded or changed, a never-loaded list is reported
  as exactly that, not as proof no custom rule exists,
  and an older shell without `list_permission_rules` is
  unavailable, not empty; status/hide act immediately
  mid-turn in `queueSubmit` like `/mcp status`,
  bare/show open the modal and wait with text kept;
  exact single words only are verbs, a tool name refuses
  unrepeated, hide changes no rule; DEMO mock rules,
  labelled.
- MCP status by typing (round 153): `/mcp
  [status|show|hide|close|-- <filter>|<filter>]`
  (palette Open MCP servers + MCP status + Find MCP
  server…) makes the MCP catalog reportable instead of
  refusing to queue mid-turn — a filter existed since
  round 117, but there was no status, so asking what is
  connected meant opening the catalog (which refreshes
  it) and reading the cards by eye
  (`parseMcpSlash`/`mcpStatusText`/`runMcpSlash`, pure
  parser+report; bare still opens, a filter still opens
  it filtered). Status counts connected (named, tool
  counts), signed-in, installed, connecting/waiting and
  errored servers in the catalog already loaded, and
  repeats no filter text. Status only reports: nothing
  opened, closed, refreshed, contacted, connected or
  disconnected, and a never-loaded catalog is reported
  as exactly that, not as proof nothing is connected;
  status/hide act immediately mid-turn in `queueSubmit`
  like `/terminal status`, show/filter open the modal
  and wait with text kept; exact single words only are
  verbs (`-- <filter>` filters a verb word), invalid
  filters refuse unrepeated, hide disconnects nothing;
  DEMO mock catalog, labelled.
- Terminal status by typing (round 152): `/terminal
  [status|show|hide|toggle|new [title]|clear|<tab>]`
  (palette Toggle terminal + Terminal status + Go to
  terminal tab…) makes the terminal panel reportable and
  mid-turn instead of refusing to queue — show/hide/new/
  clear/tab existed since round 119, but there was no
  status, so asking which tabs exist, which is active
  and whether its shell has exited meant opening the
  panel and reading the tab strip by eye
  (`parseTerminalSlash`/`terminalStatusText`/
  `runTerminalSlash`, pure parser+report; bare still
  toggles, a tab still selects). Status lists the tabs
  already there (number, title, active, exited) with the
  active shell state and folder, and repeats no output
  or command history. Status only reports: nothing
  opened, spawned, cleared or killed, no command sent;
  every verb acts immediately mid-turn in `queueSubmit`
  like `/diff` (the panel never waited for a turn);
  exact title wins over verbs, unknown/ambiguous refuse
  unrepeated, `/terminal close` still refuses; DEMO mock
  tabs, echo only, labelled.
- Diff status by typing (round 151): `/diff
  [status|show|hide|toggle|<file>]` (palette Toggle diff
  pane + Diff status + Jump to file in diff…) makes the
  diff pane reportable and mid-turn instead of refusing
  to queue — show/hide/jump existed since round 118, but
  there was no status, so asking what was in the pane
  meant opening it and reading by eye
  (`parseDiffSlash`/`diffStatusText`/`runDiffSlash`, pure
  parser+report; bare still toggles, a file still jumps).
  Status reports open/hidden, the loaded diff's files and
  +/− counts, and the loaded latest-edit review (path,
  hunks, rejected decisions) without claiming a missing
  review does not exist. Display only: nothing fetched,
  no file or decision changed, Apply decisions still
  waits mid-turn; every verb acts immediately mid-turn in
  `queueSubmit` like `/sidebar`; exact path wins over
  verbs, unknown/ambiguous refuse unrepeated; DEMO mock
  diff + mock review, labelled.
- Sidebar status by typing (round 150): `/sidebar
  [status|show|hide|toggle]` (palette Toggle sidebar +
  Sidebar status) makes the sessions sidebar reportable
  and mid-turn instead of refusing to queue — show/hide
  existed since round 123, but there was no status, so
  asking whether it was shown meant toggling it and
  toggling back (`parseSidebarSlash`/`sidebarStatusText`/
  `runSidebarSlash`, pure parser+report; bare still
  toggles). Status reports shown/hidden and the width
  default in force (narrow hides by default, wide shows)
  without claiming default-vs-explicit provenance, which
  the layout classes do not record. Display only:
  sessions/search/worktrees unchanged, explicit choice
  survives resizing, choice not stored (restart = width
  default); every verb acts immediately mid-turn in
  `queueSubmit` like `/find`, switching sessions still
  waits; unknown words refuse unrepeated; DEMO mock
  sessions, labelled.
- Find by typing (round 149): `/find
  [status|next|prev|first|last|close|-- <text>|<text>]`
  (palette Find status, plus next/previous/close while
  the bar is open) steps, reports and closes
  find-in-session from the composer and mid-turn instead
  of refusing to queue — opening/searching existed since
  round 95, but stepping/closing/reporting meant the
  find bar's buttons/keys (`parseFindSlash`/
  `findStatusText`/`runFindSlash`, pure parser+report;
  bare still opens). Only exact single words are verbs:
  other text still searches verbatim (a phrase
  containing a verb included), `-- <text>` searches a
  verb word itself, `--` alone refuses. Status counts
  the current match without repeating the query
  (closed/no-query/no-matches/capped-at-500 distinct;
  reasoning hidden by `/thinking` named as skipped);
  next/prev wrap, first/last jump to the ends
  (`landFind` re-runs the search first when a re-render
  dropped the highlighted nodes, then lands), close
  twice says already closed, stepping with nothing
  highlighted refuses. Display only, this session's
  rendered transcript only, nothing stored; every verb
  acts immediately mid-turn in `queueSubmit` like
  `/tasks`; DEMO mock transcript, labelled.
- Tasks status by typing (round 148): `/tasks
  [status|show|hide|toggle]` (alias `/todos`; palette
  Toggle task panel + Task list status) makes the task
  panel reportable and mid-turn instead of refusing to
  queue — show/hide existed since round 111, but there
  was no status, so asking how far the agent had got
  meant toggling the panel and flipping it back, and
  hiding twice claimed "hidden" again just because tasks
  existed (`parseTasksSlash`/`tasksStatusText`/
  `runTasksSlash`, pure parser+report; bare still
  toggles). Status counts done/in-progress/pending/
  cancelled from the list already loaded (unknown
  statuses count as pending, as they render;
  high-priority still open named) and names the panel
  state separately — shown, collapsed, hidden,
  armed-but-empty, no session, unavailable
  (`caps.todos === false`, never dressed as empty).
  Display only: the list stays agent-maintained and
  read-only here, hiding changes nothing stored; every
  verb acts immediately mid-turn in `queueSubmit` like
  `/theme`; edit-shaped words refuse unrepeated; DEMO
  mock tasks, labelled.
- Theme by typing (round 147): `/theme
  [status|toggle|system|light|dark]` (palette Toggle
  light/dark + Theme: System/Light/Dark + Theme status)
  makes the theme reportable and mid-turn instead of
  refusing to queue — explicit system/light/dark
  existed since round 93, but there was no status, so
  asking whether the preference was system or pinned
  meant toggling, which pins and loses system; unknown
  words were echoed back, and DEMO wrote `boc.theme`
  to storage (`parseThemeSlash`/`themeStatusText`,
  pure; bare still toggles and pins). Status reports
  the preference and the resolved theme separately
  (under system they differ); setting the current
  preference says already and never toggles back; one
  `applyThemePref` serves Settings, palette and slash
  (DEMO stores nothing). Display only, terminal panel
  dark in both themes, nothing stored in the session;
  every verb acts immediately mid-turn in
  `queueSubmit` like `/details`; unknown words refuse
  unrepeated; DEMO mock transcript, labelled.
- Details by typing (round 146): `/details
  [show|hide|status]` (palette Hide/Show tool details +
  Tool details status) makes the tool-card toggle
  reportable and mid-turn instead of refusing to queue —
  explicit on/off existed since round 94, but there was
  no status, unknown words were echoed back, explicit
  show/hide said "already" and left a hand-clicked card
  disagreeing with the preference, and DEMO wrote the
  preference to storage (`parseDetailsSlash`/
  `detailsStatusText`/`toolCardCounts`, pure; bare still
  toggles). Status reports the preference and the actual
  expanded-of-expandable count separately (per-card
  clicks override, cards with no body not counted);
  explicit show/hide re-apply to every card through the
  one `setToolDetails` (DEMO stores nothing). Display
  only, nothing stored in the session; every verb acts
  immediately mid-turn in `queueSubmit` like `/thinking`;
  unknown words refuse unrepeated; DEMO mock tool calls,
  labelled.
- Thinking by typing (round 145): `/thinking
  [show|hide|status]` (palette Hide/Show thinking +
  Thinking status) makes the reasoning-block toggle
  explicit from the composer instead of refusing the
  words — it was toggle-only, so asking which state was
  in force meant flipping it and flipping back
  (`parseThinkingSlash`/`thinkingStatusText`, pure; bare
  still toggles, show/hide never do, status counts the
  blocks rendered here). Display only: reasoning stays
  stored either way and is never sent back to the
  provider; showing mid-stream reveals rendered blocks
  plus later deltas, reasoning streamed while hidden
  appears on reload. One `setThinkingVisibility` serves
  palette and slash (DEMO writes no storage). Every verb
  acts immediately mid-turn in `queueSubmit` like
  `/jump`; unknown words refuse unrepeated; DEMO mock
  reasoning, labelled.
- Compact with a chosen tail (round 144): `/compact
  [preview] [keep <n>|<n>]` (palette Compact session
  history / Compact preview / Compact keeping N recent…)
  chooses the verbatim tail in the app instead of the
  fixed 6, and preview reports the exact counts changing
  nothing — a chosen tail meant the CLI's `--keep`
  (`parseCompactSlash`/`compactPreviewText`, pure; bare
  unchanged, keep 0 keeps none of the non-system history,
  cap 1000 refused not clamped, unknown words unrepeated).
  The shell's `compact_session_history` takes an optional
  `keep_recent` (absent = `MANUAL_KEEP_RECENT`); a named
  keep is sent only when typed, and a backend answering a
  different `keep_recent` (older shell ignoring the
  argument) refuses before confirm/apply. System messages
  always stay, the tail may grow past the ask at a tool
  boundary (named in the confirm), preview waits mid-turn
  like apply; DEMO mirrors the tail, labelled. Shell
  change contract-tested only — still uncompiled here.
- Copy by typing (round 143): `/copy
  [reply <n>|prompt <n>|status]` (palette Copy last
  reply / Copy reply by number… / Copy prompt by
  number… / Copy status) copies a named message from
  the composer instead of only its hover Copy button —
  `/copy` reached just the last reply and refused every
  argument (`parseCopySlash`/`copyStatusText`, pure;
  bare/`last`/`reply last` unchanged). Reply numbers
  count copyable replies rendered here (error bubbles
  excluded by selector, empty/reasoning-only/streaming
  steps by the text filter — the missing-Copy-button
  rule); prompt numbers are `/jump prompt <n>`'s over
  rendered prompts with ordinals, and an image-only
  prompt keeps its number and refuses (images never
  copied). A bare number refuses as ambiguous, unknown
  words unrepeated. Status/numbered/prompt copies act
  immediately mid-turn in `queueSubmit` (finished text
  only, never answering a permission prompt); bare/last
  waits with text kept, because copying the previous
  reply while one streams would mislead. DEMO captures
  the clipboard writes to assert the exact text, labelled
  — no system clipboard touched.
- Edit by typing (round 142): `/edit [prompt <n>|<n>|
  first|last]` (palette Edit latest prompt / Edit
  prompt…) opens a prompt's inline editor from the
  composer instead of going to the model — it was the
  hover Edit button only (`parseEditSlash`/
  `editSlashText`, pure; bare = latest, prompt numbers
  are `/jump prompt <n>`'s over rendered prompts with
  ordinals, compaction summaries excluded). Opening
  changes nothing: Cancel/Esc keeps the transcript,
  only Save & re-run truncates after that prompt and
  re-runs in the current mode, images kept — the same
  `startEditMessage` the button calls, which now
  refuses a second editor whoever opened the first
  (stacked editors stranded unsaved text under a
  truncating save) and focuses the open one.
  Replacement words after `/edit` refuse unrepeated;
  past-end names the prompt count; waits mid-turn like
  `/retry`; DEMO mock transcript, labelled.
- Branch from an earlier prompt (round 141): `/fork
  prompt <n> [title]` (palette Fork from prompt…) branches
  from that prompt's exchange in the app instead of only
  forking the whole transcript — the shell already took
  `keepMessages`, the CLI already branched by message
  count (`parseForkSlash`/`forkPromptKeep`, pure; prompt
  numbering is `/jump prompt <n>`'s, compaction summaries
  excluded, keep = up to the next prompt). Later messages
  stay only in the original, a truncated fork carries no
  task list, usage never copies, prompt <last> is sent as
  a plain full fork; malformed words refuse unrepeated, a
  number past the end names the prompt count, and it
  waits mid-turn like `/fork`. DEMO mirrors the core
  branch-point guard, labelled.
- Pinned by typing (round 140): `/pinned
  [status|list|open <n>]` (palette Pinned sessions status /
  Open pinned session…) lists the pinned sessions in
  sidebar order and switches to one by number from the
  composer instead of going to the model — they sat at
  the sidebar top with `/pin`/`/unpin` covering the
  current session only (`parsePinnedSlash`/
  `pinnedStatusText`, pure; `pinnedEntries` is the
  `sortSessions` order, a corrupt pinned-and-archived row
  flagged not hidden). Listing only: read from the
  sessions already loaded, nothing fetched, pinned,
  unpinned or deleted, no unpin-all verb, at most ten
  named in the report (rest counted, `open <n>` still
  takes their number); switching is `resumeSession`
  (sends no prompt, changes no pin). Status acts
  immediately mid-turn in `queueSubmit` like `/archived`
  status; open waits like `/resume`, text kept; none
  answers a permission prompt; unknown words/numbers
  past the end refuse unrepeated; DEMO mock sessions,
  labelled.
- Archived by typing (round 139): `/archived
  [status|show|hide|toggle]` (palette Archived sessions
  status / Show/Hide archived sessions (n)) shows or
  hides the archived section in the sidebar from the
  composer instead of going to the model \u2014 it was the
  sidebar Archived (n) toggle only, with no typed way
  back when the sidebar itself was hidden
  (`parseArchivedSlash`/`archivedStatusText`, pure). Bare
  shows (and unhides the sidebar), hide/toggle are
  explicit, status counts them; one `setShowArchived`
  serves toggle, slash and palette. Display only:
  nothing archived, unarchived, deleted or fetched, and
  the choice is not stored (restart hides it again); the
  open archived session stays visible while hidden,
  hidden archived sessions are skipped by session cycling
  but still found by `/search`, and switching still waits
  mid-turn. Every verb acts immediately mid-turn in
  `queueSubmit` like `/jump`; none answers a permission
  prompt; show/hide/toggle refuse during a sidebar rename
  (re-render would discard the draft) while status
  reports; unknown words refuse unrepeated; DEMO mock
  sessions, labelled. Adding the name made `/arch` prefix
  two commands, so `slashSuggestion` now returns the
  uniquely shortest prefix completion.
- Jump by typing (round 138): `/jump
  [latest|top|first|last|prev|next|prompt <n>|<n>|status]`
  (palette Jump to latest / Jump to top / Jump to
  prompt\u2026 / Previous/Next prompt) scrolls this
  transcript from the composer instead of going to the
  model \u2014 it was the Latest pill, Alt+\u2191/\u2193 and palette
  entries only, with no named-prompt or top landing at
  all (`parseJumpSlash`/`jumpStatusText`, pure). Bare/
  latest is the pill (`jumpToLatest`), top clears the
  outline and scrolls to 0, first/last/prompt <n> land
  through `landOnPrompt` \u2014 the shared tail extracted
  from round-99 `jumpToPrompt`, which prev/next still
  use \u2014 and status counts rendered prompts, the
  outlined one and the view position. Display only:
  nothing sent, fetched or stored, focus never moves
  except latest's composer focus; prompt numbers count
  rendered prompts, so a compacted-away one is not
  counted. Every verb acts immediately mid-turn in
  `queueSubmit` like `/status`; none answers a waiting
  permission prompt; unknown words/numbers past the end
  refuse unrepeated, scrolling nothing; DEMO mock
  transcript, labelled.
- Drafts by typing (round 137): `/drafts
  [status|clear|remove <n>|open <n>]` (palette Composer
  drafts status / Clear composer drafts) lists, drops
  and jumps to the per-session composer drafts stashed
  for other sessions from the composer instead of going
  to the model — they were a sidebar badge only
  (`parseDraftsSlash`/`draftsStatusText`, pure;
  `draftEntries` reads the round-96 Map newest-stash
  first, active session excluded because the composer
  itself is its draft). Draft text is never repeated
  (title/chars/lines/staged images only); drafts are
  in-memory only (never stored, gone on restart, cap
  20) and a dropped draft cannot be recovered; the
  current composer is never counted or cleared.
  `open <n>` goes through `resumeSession` (draft back
  unsent, switching sends no prompt, archived stays
  archived); an unlisted session's draft can be
  removed/cleared but not opened. Status/clear/remove
  act immediately mid-turn in `queueSubmit` like
  `/history`; open waits like `/resume`, text kept;
  none answers a permission prompt; unknown verbs/bad
  numbers refuse unrepeated; DEMO mock sessions,
  labelled.
- Context by typing (round 136): `/context
  [status|refresh|open|commands]` (palette Project
  context status / Refresh project context listing /
  Open project context in Settings) reports what
  project instructions, memory, skills, hooks and
  custom commands are in force from the composer
  instead of going to the model — it was a Settings
  section only (`parseContextSlash`/
  `contextStatusText`, pure; counts plus capped
  skill/command names, truncated/skipped counts,
  project-hooks enabled/disabled). Listing only: no
  model contacted, no hook runs, nothing changed,
  bodies/previews/hook commands not repeated
  (Settings shows paths/previews); unavailable and
  not-loaded are distinct from empty. The next turn
  re-discovers context itself, so `refresh` (the same
  `list_project_context`/`list_custom_commands`
  discovery Settings uses) only updates the listing
  and command autocomplete. Status/refresh act
  immediately mid-turn in `queueSubmit` like
  `/status`; `open`/`commands` open Settings and
  wait like `/settings`, text kept; none answers a
  permission prompt; unknown words refuse
  unrepeated; DEMO mock listing, labelled.
- Mode by typing (round 135): `/mode
  [status|plan|build|toggle]` (palette Mode status;
  Switch to Plan/Build shares the toggle handler)
  reports or sets the Plan/Build mode for the next turn
  from the composer instead of going to the model — it
  was the footer buttons, Shift+Tab and a palette toggle
  only, and `/plan`/`/build` switch-and-send
  (`parseModeSlash`/`modeStatusText`, pure). `plan`/
  `build` are explicit, never a toggle (already-that
  changes nothing); enforcement stays the backend's
  (Plan read/search/git only, mutating refused, no MCP
  tools; Build full toolset, permission-gated). Every
  verb acts immediately mid-turn in `queueSubmit` like
  `/status`, but the running turn and already-queued
  prompts keep their mode (counted in the toast) and
  none answers a permission prompt; unknown words
  refuse unrepeated; DEMO simulates, labelled.
- Status by typing (round 134): `/status [show|copy]`
  (palette Session status / Copy session status report)
  reports where-am-I — open session (pinned/archived),
  project/worktree, mode, selected model + reasoning,
  turn/permission/queue/staged/task/notification state —
  from the composer instead of going to the model; the
  pieces sat in the sidebar, footer, queue panel and
  Settings (`parseStatusSlash`/`statusReportText`, pure).
  Assembled only from already-loaded UI state: nothing
  contacted, no key/provider/MCP checked, no usage
  fetched, nothing changed (`boc doctor` stays the
  config/key diagnostic); `copy` clipboards the same
  report. Pure local report, so it acts immediately
  mid-turn in `queueSubmit` like `/voice` status (none
  answers a permission prompt); unknown words refuse
  unrepeated; DEMO reports mock state, labelled.
- Voice by typing (round 133): `/voice [status]` (palette
  Voice input (stub) hints it) reports the voice-input stub
  from the composer — it was the composer button and a
  palette entry only (`parseVoiceSlash`/`voiceStatusText`,
  pure). Still a stub: no microphone is accessed, nothing
  is recorded, transcribed or sent, and dictation needs a
  microphone-permission flow and a transcription provider
  choice that are not built (provider choice parked), so
  `/voice on`/`start`/`record` refuse naming that instead
  of pretending to listen and `/voice off` says nothing is
  running; unknown words refuse unrepeated. Pure local
  report, so it acts immediately mid-turn in `queueSubmit`
  like `/notify` status (none answers a permission
  prompt); DEMO simulates the report and accesses nothing.
- Setup by typing (round 132): `/setup
  [welcome|key|folder|permissions]` (aliases `/wizard`
  `/onboarding`; palette Run setup wizard) re-runs the
  first-run wizard from the composer, bare at Welcome or
  at the named step (1–4 too; `parseSetupSlash`/
  `setupStatusText`, pure) — it was a Settings button and
  a palette entry only. One `openOnboarding(step)` serves
  slash, palette, Settings and first run; naming a step
  while it is open jumps there instead of stacking a
  second dialog. Opening changes nothing by itself (only
  picks/save/choose inside act; a saved key goes to the
  OS keyring; Skip/Esc/finish mark `boc.onboarded`); it
  waits for a running turn and a waiting permission
  prompt, unknown steps refuse unrepeated, DEMO keys are
  discarded and folder picking needs the backend.
- Update by typing (round 131): `/update [status|check]`
  (alias `/updates`; palette Check for updates / Update
  status) drives the check-only update check from the
  composer — bare/status reports the cached session
  verdict (`state.updateLastCheck`, null = not checked
  yet, said plainly) contacting nothing
  (`parseUpdateSlash`/`updateStatusText`, pure), check
  opens Settings → Updates and runs the one
  `checkForUpdates` the Settings button and palette
  share, which caches the verdict (failed/unavailable
  included) and refuses a second concurrent invoke
  (`state.updateChecking`). Check only: no endpoint by
  default (not_configured is never up-to-date), at most
  one HTTPS request to a configured manifest, no
  download/install and no install verb; unknown verbs
  refuse unrepeated. Ordinary built-in — refuses to
  queue mid-turn like `/settings`; DEMO simulates the
  verdict (mock invocation counted for the scene) and
  contacts nothing.
- Tray by typing (round 130): `/tray [status|on|off]`
  (palette Close-to-tray status/toggle) drives
  close-to-tray from the composer — bare/status reads
  the shell's actual preference and tray availability
  (`parseTraySlash`/`trayStatusText`, pure), on/off are
  explicit through the one `setCloseToTray` the Settings
  checkbox and palette share, which reads the current
  preference first (`loadDesktopPrefs`) so already-that
  writes nothing and a failed save restores the checkbox
  to what is in force. Every verb acts immediately
  mid-turn in `queueSubmit` like `/stop`, `/queue`,
  `/history` and `/notify` management (none answers a
  permission prompt). Off by default; on hides only
  while a tray icon exists, otherwise the saved
  preference still quits on close; DEMO simulates and
  persists nothing. The palette toggle label follows
  the cached preference and stays generic until read.
- Notify by typing (round 129): `/notify
  [status|on|off|test]` (palette Turn-complete
  notification status / Send a test notification, toggle
  hinting the typed form) drives the turn-complete
  notification from the composer — bare/status reports it
  (`parseNotifySlash`/`notifyStatusText`, pure), on/off
  are explicit through the one `setNotifyTurnComplete`
  the Settings checkbox and palette toggle share (state,
  `boc.notifyTurnComplete`, checkbox and status line move
  together; already-that says so, never a toggle), test
  is the one `sendTestNotification` the Settings button
  uses (only the kind crosses the bridge). Every verb
  acts immediately mid-turn in `queueSubmit` like
  `/stop`, `/queue` and `/history` management (none
  answers a permission prompt), so `/notify on` can
  catch the turn already running. Off by default; only
  a finish while hidden/unfocused notifies, fixed
  generic text; DEMO simulates and persists nothing
  (the setter skips storage there).
- History by typing (round 128): `/history
  [status|clear|remove <n>]` (palette Prompt history
  status/Clear when entries exist) manages the ↑ prompt
  history from the composer — bare/status reports
  newest-first by number/kind/size without repeating
  entry text (`parseHistorySlash`/`historyStatusText`,
  pure; newest ten listed, older counted), remove takes
  the newest-first number, clear drops all. Status/
  clear/remove act immediately mid-turn in `queueSubmit`
  like `/stop` and `/queue` management (none answers a
  permission prompt); a valid `/history` is itself never
  recorded (`isValidHistorySlash` checked in the composer
  submit; a mistyped one records so ↑ can recall it), so
  clear truly empties the list. In-memory only (cap
  `MAX_PROMPT_HISTORY` 50, shared by recorder and
  report); stored transcripts/queue/drafts unchanged.
- Attach by typing (round 127): `/attach
  [status|clear|remove <n>]` (palette Attach image…;
  Staged images status/Clear when staged) stages and
  manages images from the composer — bare/pick/add opens
  the picker through the one `openAttachPicker` the Attach
  button uses (busy and at-cap guards live there, so the
  button no longer opens the picker at the cap only to
  refuse after a pick), status reports number/name/type/
  size (`parseAttachSlash`/`attachStatusText`, pure),
  remove takes the strip number through the chip's shared
  `removeAttachmentAt`, clear drops all. A typed path
  refuses unrepeated (picker/paste/drop is how an image is
  chosen and checked; headless `boc chat --image` is the
  typed-path route). Staged images stay per-session-draft,
  in-memory until sent; it refuses to queue mid-turn like
  every built-in except `/stop` and `/queue` management.
- Queue by typing (round 126): `/queue
  [status|clear|send-next|remove <n>|edit <n>]` (palette
  Queued prompts status; Send next/Clear hint it) manages
  the prompt queue from the composer — bare/status reports
  number/session/mode without repeating prompt text
  (`parseQueueSlash`/`queueStatusText`, pure), remove/edit
  take the panel number, clear drops all, send-next sends
  the held head. Status/clear/remove/edit act immediately
  mid-turn in `queueSubmit` like `/stop` (local bookkeeping;
  none answers a permission prompt); send-next refuses
  mid-turn with the text kept because it starts a turn, and
  an other-session head refuses in the shared
  `resumeQueuedPrompts`. Panel buttons, palette and slash
  share `clearQueuedPrompts`/`resumeQueuedPrompts`/
  `removeQueuedPromptAt`/`editQueuedPrompt`.
- Worktree by typing (round 125): `/worktree
  [list|new <name> [--base <ref>]|open <name>|remove
  <name>]` (alias `/worktrees`; palette List/Open/Remove
  worktree) drives the sidebar worktree panel from the
  composer — bare/list refreshes and reports the checkouts
  changing nothing (`parseWorktreeSlash`/
  `resolveWorktreeTarget`/`worktreeListText`, pure), new
  goes through the form's `createWorktreeSession`,
  open/remove resolve exact branch/slug/folder then a
  unique substring against a fresh listing and keep the
  shared handlers (remove's confirm + dirty force confirm;
  no typed `--force`; main checkout refused both ways).
  The busy-turn guard moved into `removeWorktree` so the
  × button shares it, and `showWorktreeCreateForm` unhides
  the sidebar before focusing the palette-opened form.
- Project by typing (round 124): `/project
  [show|pick|change]` (alias `/folder`; palette Show/
  Change project folder) reports or changes the
  session's project folder from the composer — bare/
  show/status reports the binding, worktree included,
  changing nothing (`parseProjectSlash`/
  `projectStatusText`, pure; a typed path refuses
  unrepeated, the picker is the only way in — headless
  `boc chat --cwd` is the typed-path route). `pick`
  goes through the one `pickProjectFolder` the sidebar
  button uses, whose guards now live in that shared
  path: DEMO, a missing shell command and a running
  turn toast plainly instead of the old silent return.
  Retargeting keeps the transcript, moves no files,
  clears a worktree binding (checkout/branch stay).
- Sidebar by typing (round 123): `/sidebar [show|hide]`
  drives the sessions sidebar from the composer — bare
  toggles like Ctrl+B, show/hide explicit
  (`parseSidebarSlash`, pure; unknown arguments refuse
  unrepeated). One `setSidebarVisible` serves slash, the
  ☰ button, Ctrl+B, the palette and `openSessionSearch`'s
  unhide; it sets both layout classes
  (`.sidebar-hidden` / `.sidebar-open`) plus
  `aria-pressed`, so an explicit choice survives resizing
  across the 900px breakpoint (the old per-width toggle
  left the other class stale). `sidebarVisible()` mirrors
  the CSS exactly (wide: not hidden; narrow: open).
  Display only, nothing stored — a restart starts from
  the width default.
- Undo by typing (round 121): `/undo [count|all|status]`
  and `/redo [count|all|status]` (palette Undo/Redo
  several edits… fill the composer; Undo stack status
  runs `/undo status`) drive the snapshot stack from the
  composer — the last round-104 no-argument built-ins, so
  `NO_ARG_SLASH` is deleted and every older built-in
  validates its own argument. Bare and count-1 keep the
  single `doUndoRedo` path with its ask-before-forcing
  dialog; a multi run (`parseUndoSlash` pure,
  `runUndoSlash`) fetches the fresh depth first, refuses
  an over-depth count whole, then invokes
  `undo_last_edit`/`redo_last_edit` one at a time with
  `force: false` — never forcing in bulk — stopping at
  the first refusal (divergence, session switch, turn
  starting) and reporting done-of-wanted; `status` is
  `get_undo_state` only. `state.undoBusy` serialises a
  multi run against the buttons/shortcuts. DEMO keeps
  real mock stacks (`undoStack`/`redoStack` +
  `demoSyncUndo`) so multi moves several entries.
- Help by typing (round 120): `/help [filter]` (palette
  Find a command…) opens the command palette already
  filtered via the one `openPalette(filter)` shared with
  Ctrl+P, the Commands button and the DEMO scenes — a string
  filter replaces the box text before render, bare clears
  it as every open did before; only a string counts, so a
  click event can never become filter text, and a blocked
  open (permission prompt) returns false so `/help` can say
  so. Built-in palette hints carry the slash-menu
  descriptions, so the fuzzy filter matches what a command
  does, not only its name (`parseHelpSlash`, pure;
  punctuation-only/over-100 refuse unrepeated, a lone `/`
  lists slash commands). Filtering runs nothing; picking an
  entry is still the act. SignPath preparation (same round,
  docs/CODE-SIGNING.md): policy/roles/privacy page, consistent
  binary metadata (publisher/copyright/authors, version
  pinned across Tauri/Cargo by a UI test), parked
  `.github/workflows/release.yml` (source build + tests +
  SHA-256 hashes + no-op signing placeholder), MSIX second
  channel noted — nothing applied for or published.
- Terminal by typing (round 119): `/terminal
  [show|hide|new [title]|clear|<tab>]` (palette Go to
  terminal tab…) drives the panel from the composer —
  bare toggles as before, show/hide explicit (hiding
  kills nothing; shells keep running), `new [title]`
  spawns one titled tab, `clear` empties the active
  tab's output only (shell/history untouched, panel
  visibility unchanged), and a name/number selects a
  tab that already exists — exact title (wins over the
  keywords), then a unique substring, or its 1-based
  number (`parseTerminalSlash`, pure; exited tabs stay
  selectable). `/terminal close` refuses as ambiguous
  (hide the panel vs kill a shell — it does neither;
  kill/exit/quit likewise); ambiguous lists matches,
  unknown refuses unrepeated naming the tabs, no tabs
  yet opens nothing. One `openNewTerminalTab` spawns
  exactly one tab for slash, palette and Ctrl+Shift+`
  — the old palette/shortcut path spawned a second
  shell when none existed (opening the panel spawned
  the first).
- Diff by typing (round 118): `/diff [show|hide|<file>]`
  (palette Jump to file in diff…) jumps to one file's
  section in the diff already shown — exact path, exact
  basename, then a unique substring (`parseDiffSlash`,
  pure) — opening the pane, scrolling the file head to
  the top of the diff body and marking it
  (`jumpToDiffFile`); the file chips are buttons calling
  the same jump, and a `+++ b/`-only diff gets a jumpable
  head (`/dev/null` never a file). Bare toggles as
  before, show/hide explicit. It fetches nothing and
  changes no file — display only; ambiguous lists
  matches, unknown refuses unrepeated naming the diff's
  files, no diff yet opens nothing.
- MCP filter by typing (round 117): `/mcp [filter]`
  (palette Find MCP server…) opens the catalog already
  filtered via the one `openMcp(filter)` shared with
  `/connect mcp`, the button and the palette — a string
  filter replaces the box text before render, bare keeps
  it as left and selects it; only a string counts, so a
  click event can never become filter text. The box rule
  is one case-insensitive substring over id + name +
  description (id new, so `google-drive` matches);
  term-less/over-100 filters refuse unrepeated and open
  nothing (`parseMcpSlash`, pure). Filtering connects
  nothing; Connect on a card is still the act.
- Resume by typing (round 116): `/resume [title-or-id]`
  (and `/sessions [title-or-id]`; palette Resume session
  by name…) resolves against `state.sessions` — the
  sessions already listed, archived included, nothing
  fetched — exact id, exact title, unique id prefix
  (4+), then a unique all-tokens title/project/branch
  match (`resolveResumeSlash`, pure). Message bodies are
  not searched (`/search` does that); ambiguous lists
  matches (title + short id, pinned/archived flagged),
  unknown refuses unrepeated, bare still opens session
  search. The switch is `resumeSession` →
  `selectSession` (draft swap etc.), serialised on the
  session-cycle chain, refused mid-turn/rename;
  an archived target opens still archived with the
  archived section shown.
- Named new session (round 115): `/new [title]` (alias
  `/clear [title]`; palette New named session…) parses the
  title with core's exact rules (`parseNewSlash`: trimmed,
  one line, ≤200 characters, refused not truncated, invalid
  creates nothing) and passes it to `create_session`; bare
  `/new` is untitled as before and no prompt is sent.
- Session export calls the shell's native `export_session`
  (save dialog; rendering is core `export`, shared with
  `boc sessions export` — the shell only owns the dialog and the
  write, so the rendering is unit-tested headlessly). Round 114:
  `/export [markdown|json]` (palette both; top-bar button stays
  Markdown) passes the format through — the UI used to hardcode
  Markdown, so a restorable export meant the CLI. Unknown
  formats refuse unrepeated and export nothing. A JSON
  export restores with `boc sessions import` (validated envelope,
  size/image caps; system messages dropped and counted, project/
  worktree binding dropped unless `--keep-project` keeps it or
  round 363's `--directory <dir>` binds the session to that
  existing folder instead (core `ImportBinding`; canonicalised,
  never created, worktree never carries over, contradicts
  `--keep-project`), fresh id and
  `(imported)` title, usage never fabricated; Markdown is
  read-only and refuses import by name). Only DEMO (mock
  transcript, labelled) and an older shell without the command
  fall back to a UI-built download — its JSON is the core
  envelope shape from `list_messages`/`get_todos` (messages +
  task list verbatim; pin/archive timestamps are not in the
  session DTO, so that state is not carried, nulls never
  fabricated, toast says so); a cancelled dialog writes
  nothing and says so. Round 361:
  `/export [--sanitize] [markdown|json] [--sanitize]`
  (palette sanitized forms too) passes `sanitize: true`
  to the shell, which runs core's exact
  `export_from_store_with_options` redaction (below) —
  DEMO/older-shell refuse a sanitized request downloading
  nothing, never an unsanitized fallback.
- The custom-provider form is backed by `get_custom_provider` /
  `set_custom_provider`: it prefills from the backend, shows its
  applied state (badge + status with the config path), and sends
  empty strings to clear fields (the shell's clear semantics —
  `null` would mean "leave unchanged"). The config.json-snippet
  fallback appears only when the shell lacks the command; DEMO
  simulates with `applied: false`. No endpoint draft is kept in
  `localStorage` (older draft keys are removed on sight).
- Manual compaction (round 92): `/compact` (palette too) calls
  the shell's `compact_session_history` twice — dry-run preview,
  confirm with the exact counts, apply — both the same core
  `compact_messages_manual` (no threshold, system + the
  recent tail verbatim — 6 by default, a chosen count since
  round 144 — offline extractive summary budgeted to roughly half
  the summarized history, would-not-shrink and nothing-older
  skips change nothing). Apply persists via `replace_messages`
  and the UI reloads the transcript, so the divider is the
  persisted summary. `boc sessions compact-history <id>
  [--keep <n>] [--yes] [--json]` is the same call headlessly
  (dry run by default), distinct from the disk-reclaiming
  `boc sessions compact`.
- Compaction renders from core's real `compacted` agent-event
  (removed count, estimated tokens before → after) as an
  in-transcript divider; the `send_message` aggregate renders it
  only if the live event was missed, never twice. On reload, the
  persisted summary message (core's `SUMMARY_HEADER` prefix)
  re-renders as the same divider with the summary text in a
  collapsible, not as a user bubble.
- Plan/Build is a top-bar toggle (Shift+Tab in the composer)
  whose state is sent as `mode` with every turn; enforcement is
  the backend's (below), the UI only makes the state unmissable
  (amber composer, read-only note). `@` in the composer opens
  autocomplete over `list_project_files` (cached per session,
  invalidated on project change); picking inserts `@path` text
  only — attachment happens in the backend on send, and outcome
  chips render from the live `mentions` event (result aggregate
  as fallback, never twice). Chips are not stored, so they do
  not reappear on reload.
- Edit (any user message) / Regenerate (latest only) truncate
  the DOM from that message and call `edit_message` /
  `regenerate_message`; a rejected rerun reloads the transcript
  from the backend rather than leaving the DOM truncated.
- The task panel renders the agent's `todo_write` checklist from
  live `todos` agent-events (`get_todos` on session switch, result
  aggregate as fallback — a non-empty list only, so an early-return
  result cannot wipe the panel). It is read-only in the UI and
  labelled agent-maintained/saved-with-session. Subagent (`task`)
  cards render child tool calls nested under the card from
  `subagent` agent-events. Core tags child events with its own
  task id, not the parent call id, so the first event from a child
  is assigned to the earliest unassigned task card with the same
  description and activity is keyed by task id after that —
  parallel children, even with identical descriptions, keep
  separate activity lines. Permission prompts carry the parent
  `tool_call_id` from the shell, so a prompt flips the right card
  among several same-tool cards.
  Undo/Redo buttons (Ctrl/Cmd+Z / Ctrl/Cmd+Shift+Z, never stolen
  from text fields) reflect `get_undo_state`; a diverged file
  surfaces core's refusal in a confirm dialog before forcing.
- Design familiarity (round 84, docs/DESIGN-AUDIT.md): sessions
  sidebar, chat centre, Plan/Build + model picker in the composer
  footer under the prompt, diff right, terminal below — the layout
  OpenCode users already know, with our own branding (no name,
  logo, or trade dress). Built-in slash commands (/new, /models,
  /sessions, /plan, /build, /undo, …) are handled locally in the
  UI and never sent to the model; a custom Markdown command with
  the same name keeps precedence, and /compact is the real
  manual compaction (round 92, above). Ctrl+X leader deliberately not
  adopted (it is Cut in a desktop text field); Ctrl+B sidebar and
  Ctrl+O session search instead.
- The command palette (Ctrl/Cmd+P, Ctrl+Shift+P alias, or the Commands button)
  fuzzy-filters actions, sessions, models and theme choices and
  calls the same handlers as the buttons/shortcuts — it adds no
  behaviour of its own and never opens over a permission prompt.
  Theme (Settings → Appearance, or the palette): System/Light/Dark,
  persisted as `boc.theme`, resolved pre-paint by `theme-init.js`.
- Session search (sidebar, Ctrl/Cmd+O) debounces into
  `search_sessions` and renders hits (title/message, snippet)
  above the always-whole session list; a hit opens the session
  and flashes the matching message (`data-message-index`).
  Sequence numbers keep a slow earlier query from overwriting a
  newer one; an older shell without the command says search is
  unavailable. DEMO searches the mock transcripts with the same
  AND/phrase rules.
- The Usage panel renders `get_usage_summary` verbatim: session
  + all totals, per-model rows, recent calls. Cost text always
  carries the unknown-pricing count when there is one; the
  topbar button shows this session's recorded tokens. DEMO
  numbers are mock and badged.
- MCP cards distinguish **connected** (tools exposed to the agent,
  each call permission-gated) from **signed in** (tokens stored,
  nothing exposed until Connect succeeds, with a Connect button to
  do it). DEMO cards say simulated and connect nothing.

## Shell commands (`src-tauri/src/main.rs`)

| Command | Backed by | Status |
| --- | --- | --- |
| `list_models` | `boc_core::provider::presets` + live `GET /models` when a key is available, static list otherwise | Real. Ids encode `preset::model`; presets with neither get a placeholder explaining what is missing. |
| `list_sessions`, `create_session`, `list_messages` | `boc_core::sessions::SessionStore` (SQLite at `<config_dir>/sessions.db`, shared with the CLI; core `paths` migrates a pre-round-25 data-dir database over, sidecars first, and leaves a second database untouched with a warning) | Real. Session DTOs carry `project_path` plus `pinned`/`archived` flags, in core list order (pinned first, archived last); `create_session` accepts an explicit one (validated) or uses the current project folder, and (round 115) an optional `title` for `/new [title]`, validated by core `validate_session_title` before creation (trimmed, one line, ≤200 chars, refused not truncated; absent = "New session"; an older shell ignoring it is renamed via `rename_session` by the UI, or the failure is toasted plainly). |
| `search_sessions` | `SessionStore::search` | Real (shell uncompiled, below). Full-text over titles, project paths, message bodies incl. tool calls/results (stored system messages excluded); terms ANDed across a session, `"quoted phrases"` kept together, case-insensitive substring. Hits: session, transcript `message_index` (`null` for title), role, snippet, match count, pinned/archived flags (archived sessions are searched, not hidden); best sessions first, limit clamped 1..=200. Decoded scan, not FTS — local store, no JSON-payload false positives. |
| `get_usage_summary` | `SessionStore::usage_summary` (core `usage`) | Real (shell uncompiled, below). All-time + session totals, per-model breakdown, recent calls. Usage is recorded in the turn runner per provider step (parent `usage` events + subagent children via the task sink), whatever the turn outcome; cost estimated at record time only from known pricing (config `model_pricing` override > provider pricing cached from `list_models` > free flag/`:free`), else `null` and counted as unknown-pricing. Endpoints that never report usage record nothing. |
| `set_session_pinned`, `set_session_archived` | `SessionStore::set_pinned` / `::set_archived` | Real (shell uncompiled, below). Returns the updated DTO (`pinned`/`archived` flags); unknown id is an error. Never both pinned and archived; `updated_at` not bumped. |
| `rename_session`, `delete_session` | `SessionStore::rename` / `::delete` | Real. Rename trims, rejects empty, caps at 200 chars, unknown id is an error. Delete cascades to messages, task list and usage, and returns `false` for an unknown id. |
| `fork_session` | `SessionStore::fork` | Real (shell uncompiled, below). Branches a session atomically: transcript + project/worktree binding copied (worktree fork shares the checkout), task list on a full fork only, recorded usage never copied; optional `keep_messages` branches from an earlier point, optional `title` (else `"<title> (fork)"`, numbered). Unknown id / out-of-range count is an error. |
| `export_session` | core `export_from_store_with_options` rendering + tauri-plugin-dialog native save dialog | Real (shell uncompiled, below). Markdown by default (`"md"` accepted) or JSON (core message shape, round-trips); unknown session/format errors before the dialog; cancelling returns `null` and writes nothing; a missing extension is appended and the result reports the path actually written, format, title and message count. The UI's Export button (Markdown) and `/export [markdown|json]` (round 114) call this; DEMO/older-shell fallback is a labelled UI download (JSON envelope shape, pin/archive state not carried). Round 361: `sanitize: true` runs core's exact redaction (structure only, sanitized JSON marked/import-refused, `-sanitized` name from the redacted title, result `sanitized`); DEMO/older-shell refuse sanitized requests, never unsanitized fallback. |
| `pick_project_folder` | tauri-plugin-dialog native picker + `SessionStore::set_project_path` | Real (shell uncompiled, below). Returns the picked folder or `null` on cancel; remembers it as the current project and, given a `session_id`, retargets that existing session so its next turn runs there. Unknown session id errors before the dialog; a session deleted mid-dialog is reported. |
| `send_message` | `AgentLoop::run_messages_streaming` + built-in tools + connected MCP servers' tools (`register_into` per turn) + `PermissionGateHook` | Real streaming turn: every `AgentEvent` is forwarded as `agent-event` (`{"type":"text_delta","data":…}` etc.), plus shell-only `diff` / `permission_request` variants in the same shape. MCP tools are namespaced `mcp__<server>__<tool>` and default to "ask" in the gate. Core compaction (80% of the model's known context window, else ~100k estimated tokens) forwards a `compacted` agent-event and aggregates into the result; a compacted turn's transcript is persisted wholesale via `SessionStore::replace_messages` (below). The return value aggregates the turn (final message, tool cards, joined diff, compaction, mode, mention outcomes) for callers that don't consume events. Takes `mode` (`"plan"`/`"build"`, absent = build, unknown rejected): plan registers no MCP tools, offers only read-only built-ins, appends the plan instruction to the per-turn system prompt, and core refuses mutating calls before the gate. `@path` mentions expand via core `mentions` against the project root (sandboxed, capped, outcomes in the result + a live `mentions` agent-event; stored text stays as typed). Optional `attachments` (images, core-validated magic bytes/caps) persist with the user message and go to the provider as vision `image_url` parts; content may be empty with images attached. |
| `edit_message`, `regenerate_message` | `SessionStore::truncate_messages` + core rerun validation (`prepare_rerun`, ordinal addressing) + the shared turn runner | Real (shell uncompiled, below). Addressed by user-message ordinal + expected content, verified before truncating (compaction summaries are never targets); model/key/target validation precedes truncation. The stored tail from that message is discarded and a fresh turn runs in the given mode with mentions re-read and the stored image attachments re-sent (edit changes text only; clearing text is allowed only when images remain, checked before truncating). No undo/branching; a provider failure mid-rerun leaves the user message, old reply discarded. |
| `list_project_files` | `boc_core::mentions::list_project_files` | Real (shell uncompiled, below). Sorted project-relative paths for `@` autocomplete: gitignore-aware, VCS/build dirs and symlinks skipped, capped at 2000 (200 when a query filters). Runs on a blocking thread. |
| `respond_permission` | Oneshot reply into the paused `PermissionGateHook` prompt | Real. Returns `null`; the turn continues inside the original `send_message` call. Unknown decisions fail closed (deny); a prompt unanswered for 10 minutes denies. |
| `respond_question` | Oneshot reply into the paused `question` tool (round 218) | Real (shell uncompiled). `answers: null` dismisses/cancels; answers are validated against the questions asked before unblocking, an invalid reply is refused and the form stays open; unanswered for 10 minutes counts as dismissed. The form itself arrives as a `question_request` agent-event. |
| `stop_turn` | core `agent::CancelToken` installed per turn in `AppState.current_cancel` | Real (shell uncompiled, below). Round 90: pulls the running turn's stop switch — the loop drops the in-flight provider/tool future (child processes are `kill_on_drop`, subagent children share the token via `TaskTool::with_cancel_token`), emits one terminal `{"type":"cancelled"}` agent-event (distinct from `error`), fires `turn_end` hooks, and the original `send_message` returns its aggregate with a Stopped message. A waiting permission prompt's reply channel is dropped with its pending entry. Returns `{stopped: bool}` — `false` when no turn was running. The token is installed before anything is stored and cleared by a drop guard on every return path, so a stale token cannot claim a later stop. Completed tool effects are not rolled back; the partial transcript is not returned, so only the stored prompt is in history and the session stays continuable. The CLI pulls the same token on Ctrl+C (exit 130; a second Ctrl+C force-quits, for a permission prompt blocked on stdin). |
| `list_permission_rules` / `set_permission_rule` / `remove_permission_rule` / `reset_permission_rules` | core `permissions` gate in `AppState` | Real (shell uncompiled, below). Settings audit/revoke of persisted allow-always/deny-always rules; same `<config_dir>/permissions.json` as the CLI (aligned round 24). Edits refused while a turn runs (the turn clones the gate and writes it back). Tool names normalized via `gate_tool_name`; input validated in core. |
| `get_todos` | `SessionStore::get_todos` / live per-session `TodoStore` | Real (shell uncompiled, below). The persisted task list for the panel on session switch; live updates during a turn arrive as `todos` agent-events (the store listener persists via `set_todos` before emitting) and in the send-result aggregate. |
| `get_undo_state`, `undo_last_edit`, `redo_last_edit` | Core `snapshots::SnapshotStore` (per-session, in-memory) | Real (shell uncompiled, below). Undo/redo restore the before/after contents captured by `write_file`/`edit_file`; refused while a turn runs, refused on divergence unless `force`, refused outside the session's project root even forced. Returns the outcome, new stack state, and a diff of what changed for the diff pane. `bash` mutations are not captured; snapshots do not survive a restart — the UI titles say so. |
| `list_mcp_catalog` | `boc_core::mcp::catalog` + installed ids + live clients + keyring token check | Real. Per entry: `connected` (live server, tools exposed), `authenticated` (unexpired OAuth tokens, not necessarily connected), `status`, live `tools`. |
| `connect_mcp` | `mcp::install` into `mcp.json`, then core `mcp::client` adapter per transport | Local stdio: spawns, `initialize` + `tools/list`, stays connected, tools registered into each turn. Remote OAuth: discovery + dynamic registration + browser sign-in in the background, returns `pending_oauth`; completion via `mcp://oauth-complete` after the streamable-HTTP connect, ending `connected` (or `authenticated` if sign-in worked but the endpoint connect failed). Already-signed-in and no-auth remote servers connect straight away. Legacy SSE / token-env: installed only, message says not connected. |
| `disconnect_mcp` | Stops a live server (local process / remote session) and/or deletes stored OAuth tokens | Real. Removed from the live map first, so the next turn registers none of its tools. The entry stays installed in `mcp.json`. |
| `get_custom_provider`, `set_custom_provider` | core `AppConfig` (`config.json`, non-secret settings only) | Real (shell uncompiled, below). `set_custom_provider` re-reads config.json under the config lock, merges (absent/`null` field = leave unchanged, empty string/list = clear; clearing everything removes the `custom` entry), validates the base URL (http(s), host, no credentials/query/fragment), saves, then swaps in-memory config — so the endpoint applies to the next `list_models` / `send_message` with no restart. A hand-written `api_key` in config.json is preserved; the command never accepts or returns a key (that stays `set_api_key` → keyring). Both return the effective DTO: `applied: true`, `configured` (base URL set), `base_url`/`model(s)`, `has_api_key`, `config_path`, message — which is what the Settings form's applied badge/status render. |
| `list_custom_commands` | core `commands::discover_commands` (project `.boc/commands` + `.opencode/command(s)`, user `commands/`, plugin folders) | Real (shell uncompiled, below). Returns name/description/argument-hint/mode/model/source/plugin/source-path/warnings per command plus skipped-file errors and the config/project dirs — never command bodies. Expansion happens in the shared turn runner: `/name args` expands before model/key validation (frontmatter mode wins, model applies only for a known preset, both reported in the result's `custom_command`), unknown `/name` errors before anything is stored/truncated, `//text` is literal, stored text stays as typed, mentions expand over the expanded prompt. |
| `list_project_context`, `set_project_hooks_enabled`, `add_memory` | core `instructions::load_instructions` + `memory::load_memory` + `skills::discover_skills` + `hooks::discover_hooks` | Real (shell uncompiled, below). Lists instruction and memory files (path/scope/chars/truncated/preview — never full bodies), skills (name/description/source/path/resources/warnings), hooks (event/matcher/command/source/enabled/disabled-reason) and every skipped entry. `set_project_hooks_enabled` persists the project-hooks opt-in (`enable_project_hooks` in config.json, re-read-merge-save like the custom provider) and returns the refreshed listing; `BOC_ENABLE_PROJECT_HOOKS` overrides the persisted value and the DTO reports the effective state. The turn runner re-discovers all four per turn: instructions + memory + skills index join the per-turn system prompt, `load_skill` registers when skills exist, `remember` (gated, plan-excluded) and `memory_search` register for memory, hooks wrap the loop (executions stream as `hook` agent-events), subagents share instructions/memory/skills/tool-hooks (read-only `memory_search`, never `remember`), and the send result carries a `context` summary. `add_memory` is the direct append behind both the Settings form and `/remember` (round 106; user typing it themselves, no prompt; returns outcome + refreshed listing). |
| `check_for_updates` | core `update::check_for_updates` | Check-only stub (shell uncompiled, below). No default endpoint: unconfigured returns `not_configured` with no network request and never claims up-to-date. `BOC_UPDATE_URL` overrides config `update_url`; HTTPS manifest (HTTP loopback only), timeout + size cap, semver compare. `can_install` always false — no installer/signing/release channel yet (docs/RELEASING.md). |
| `get_desktop_prefs`, `set_close_to_tray` | core `AppConfig.close_to_tray` (`config.json`) + tray state | Real (shell uncompiled, below). Close-to-tray is opt-in, default off; persisted re-read-merge-save. The window-event handler hides on close only when opted in AND the tray icon was created (`should_hide_on_close`), so the window can never be hidden with no way back. The tray menu (Show/Hide/New session/Settings/Quit) is built in `setup`; New session/Settings show the window and emit `tray://action` for the UI; left-click toggles where the platform reports tray clicks (Linux/appindicator: menu is the reliable path). Tray creation failure is non-fatal and reported via `tray_available: false`. |
| `notify_turn_complete` | tauri-plugin-notification (Rust only; no JS plugin permissions granted) | Real (shell uncompiled, below). Takes only a kind (`complete`/`error`/`test`); fixed generic title/body chosen in the shell — reply text, session titles and paths never cross. Unknown kinds error. The UI owns policy: opt-in (`boc.notifyTurnComplete`, default off), only when the window is hidden/unfocused, never on a permission pause; the Settings test button bypasses the gate on explicit click. Result says "handed to the OS" — OS muting is not reported back. Voice input has no shell command: it is a UI stub that accesses no microphone. |
| `set_api_key`, `list_api_key_status` | `boc_core::keyring_store` (OS keyring, in-memory fallback with warning) | Real. Keys are never logged, written to config, or returned; `set_api_key` reports `persistent` so the UI can warn when the fallback is in use. Env vars also honoured via `resolve_api_key`. |
| `terminal_spawn`, `terminal_write`, `terminal_resize`, `terminal_kill` | `boc_core::terminal::TerminalSession` (real PTY) | Real. Output pumped to `terminal://output`; `terminal://exit` when the shell ends. |
| `run_shell_escape` | core `shell_escape::run_shell_escape` + `format_shell_escape_message` | Round 86 `!command` composer escape: runs the user's own command in the session root (stdin closed, 20000-char-per-stream cap, 120s timeout) and appends the labelled result as a user message; no model contacted, no permission prompt (typing is consent, like the terminal). `boc run` is the same runner in the CLI (exit mirrored, 124 on timeout). Shell uncompiled on the dev VM (missing webkit2gtk/gtk). |

The shell crate is **excluded from the root workspace** and carries its
own empty `[workspace]` table. That keeps `cargo test` for the core
working on machines without webkit2gtk dev libraries — including the VM
this MVP was written on, which is also why `src-tauri` is currently
**uncompiled and unverified** (`cargo check` there fails in the
`gdk-sys` build script before reaching the shell crate). The shell logic
was type-checked against `boc-core` with a stub `tauri` module. First
build on Windows/Linux may need small fix-ups; the code sticks to
documented Tauri 2 patterns (`tauri::Builder`, `generate_handler!`,
`State`, `Emitter`, `withGlobalTauri`, a `capabilities/default.json`
granting `core:default`, `core:event:default` and
`dialog:allow-open` for the folder picker).

Bundle config is active and icons exist, but no installer has been
built. `scripts/build-windows.ps1`/`.bat` (prerequisite checks, tests,
unsigned NSIS/MSI via `cargo tauri build`) and `.github/workflows/`
(`ci.yml` tests, manual-only `windows-build.yml` unsigned artifacts,
no releases) are prepared locally and **parked — not published, run
nowhere**. The bundle identifier (`app.betteropencode.desktop`) and
the project name are placeholders, parked until decided; changing
the identifier after a release would break app identity (updates,
keyring entries, per-app data). Parked-approval checklist:
docs/RELEASING.md.

## Data flow for one chat turn

1. UI calls `send_message(sessionId, model, content, mode, attachments?)` (or
   `edit_message` / `regenerate_message`) and keeps the promise
   pending for the whole turn.
2. Shell resolves preset (core `provider::resolve_provider`, the
   same rule `boc models`/`boc chat` use) + API key
   (keyring → user config → env var; the CLI orders env →
   keyring → literal and prints the source, never the value),
   loads history from `SessionStore`. For edit/regenerate it then
   verifies the target (ordinal + expected content) and truncates
   the stored transcript there; only after all validation. It
   appends the user message as typed, expands `@file` mentions
   into the model-facing copy (outcomes emitted as a `mentions`
   agent-event), and prepends the system prompt per turn (plan
   mode appends its instruction; never persisted either way).
3. Before each provider step the core loop compacts if the
   transcript is over its token budget: older non-system messages
   become one summary `user` message (provider-written, extractive
   fallback), system + recent stay verbatim, and a `compacted`
   agent-event (`removed_count`, `tokens_before`, `tokens_after`)
   is forwarded for the UI divider.
4. The shell builds the turn's tool registry from the built-ins
   (sandboxed to the session's project root; todo tools bound to the
   session's persisted task list, file tools capturing into its
   undo stack) plus the read-only subagent `task` tool (both modes)
   and, in build mode, every connected MCP server's tools via the
   core adapter. In
   plan mode no MCP tools are registered, the loop offers only
   read-only tool definitions, and any mutating/unknown call is
   refused by the loop before the permission gate (fed back as a
   tool error so the model keeps planning). The core agent loop
   streams: `text_delta` / `reasoning_delta` / `tool_call_delta`
   fragments, then an assembled `tool_call` per call. The permission
   gate decides allow / deny / ask (MCP tool names match no built-in
   rule, so they default to ask); "ask" emits a
   `permission_request` agent-event and pauses the loop until the UI
   answers via `respond_permission`. Each executed call ends with a
   `tool_result` event; denials and tool errors are fed back to the
   model as error results, not fatal.
5. File edits (`write_file` / `edit_file`) capture an undo snapshot,
   are diffed by the core diff module against the pre-edit content
   and pushed as `diff` events; the UI colours the unified diff
   (+/−/@@) and refreshes the Undo button. `todo_write` updates
   persist and push as `todos` events; a `task` delegation streams
   child activity as `subagent` events under its card.
6. The turn ends with exactly one terminal event (`done` with the final
   message, or `error`). Persistence depends on compaction:
   uncompacted, assistant tool calls, tool results and the final
   answer are appended to the session store; compacted, the whole
   returned transcript (minus the shell's per-turn system prompt,
   which is never persisted; a system message already in stored
   history is kept) atomically replaces the stored one via
   `SessionStore::replace_messages` — summary, kept tail and the
   turn's new messages together, exact for any number of
   compactions in the turn. The next turn therefore starts from
   the compacted context instead of re-summarizing full history,
   and exports/reloads show the summary where the replaced
   messages were. On error core returns no partial transcript, so
   only the user message is in history and a compaction that
   happened before the failure is not persisted (the next turn
   compacts again). A persist failure (e.g. session deleted
   mid-turn) is logged, not fatal. `send_message` returns the
   aggregate — which the UI uses only to fill gaps, never to
   re-render what already streamed.

The CLI (`boc chat`, `--plan` for plan mode, `@path` mentions
expanded the same way, `--image <path>` attachments, and round
369 `--file`/`-f <path>` attachments — core
`mentions::attach_files`, confined to the turn root, text under
the mention caps, image content routed to the image path,
unattachable files refusing before storage/contact) runs the same
loop through `AgentLoop::run_messages_streaming` with a terminal
prompt as the gate's "ask"
callback. It registers the same `task` subagent tool (child activity
printed to stderr) and todo tools (checklist printed on change, final
list persisted with the session); its undo snapshots are in-memory
per process, so a one-shot CLI run reports captured edits but cannot
undo after exit — the usage text says so. Round 52: a headless turn
no longer always starts a new session — `--session <id-or-prefix>`
or `--continue` (latest active session bound to cwd) continues an
existing one with the shell's exact transcript layout (fresh system
prompt, stored history, expanded prompt), its task list seeded into
the todo store, tools rooted at the session's project/worktree
binding, the typed prompt stored before the run, and only the new
turn appended (a compacted turn replaces wholesale, as in the
shell). Archived/unknown/missing-folder sessions are refused before
anything runs.
Round 59: `--prompt-file <path|->` reads the whole
prompt from a file or stdin instead of argv (validated — UTF-8,
1 MiB cap read at cap+1, non-empty, no NUL — right after parsing,
before config/provider/session are touched; prompt words beside
it refused; content then flows through the exact argv path, slash
commands and mentions included). A stdin prompt leaves stdin at
EOF, so a permission ask denies; the CLI warns rather than
auto-approving. Round 60: `--dry-run` stops the chat flow
after resolution/validation/context discovery and before
provider construction, MCP connect, session creation/storage
and hook execution, printing a sizes-and-names-only preview
(text, or one JSON object with `--json` instead of the event
stream). A fresh preview never opens the session store; a
continued preview opens the canonical DB only if it exists
(no legacy move, no creation). `--worktree` is refused: the
checkout does not exist yet, so the preview would root at
the wrong folder. MCP actions mirror the connect gates
(plan/`--no-mcp`/disabled/problem/unsigned/would-connect).
Round 61: `--max-steps`/`--timeout` bound the turn (core
`AgentLoop` budget; the deadline drops the in-flight call).
Round 62: `--retries <n>` (0–5, default 0) sets a core
`RetryPolicy` on the shared provider, so agent steps, subagent
children and compaction summaries each retry transient
408/429/5xx/connect failures that occur before any content
streams (backoff + `Retry-After`, announced as a `retrying`
agent-event; mid-stream and other-4xx failures never retry).
Failed attempts do not consume the step budget; the wall-clock
deadline bounds backoff too. The shell sets no policy yet —
retries stay opt-in because a chat POST is not idempotent —
but forwards the event generically and the UI renders it.
Round 63: sampling controls. Core `SamplingParams`
(temperature 0–2, per-call `max_output_tokens` cap sent as
`max_tokens`) resolves flag-over-config field by field with
sources (`SamplingParams::resolve`, one validator for flag,
config file and shell — NaN/inf refused, an invalid winning
config value refuses naming the key and fix, a flag override
of a broken config value works). `boc chat --temperature` /
`--max-output-tokens` set them per turn; `temperature` /
`max_output_tokens` in `config.json` (settable via
`boc config set`, stored as JSON numbers) are standing
defaults the shell also applies (validated before anything
is stored; no per-turn UI control yet). Unset sends neither
field — provider defaults apply and models that reject a
field keep working. The dry-run preview and `--json` session
line report effective values + sources.
Round 64: per-turn tool allowlist. `boc chat --tools <a,b>`
(repeatable, exact names) / `--no-tools` narrows the registry
the turn builds via core `ToolRegistry::retain_only` (with
`unknown_names` for validation): removed tools are absent —
not offered in the provider request (an empty list omits the
`tools` field entirely) and not executable if the model
hallucinates a call. Validation is layered by what is
knowable when: syntax + never-existing names + flag-known
contradictions (mutating name with `--plan`, MCP name with
`--plan`/`--no-mcp`, `load_skill`/`memory_search` with
`--no-skills`/`--no-memory`, `--tools` with `--no-tools`,
duplicates) refuse at parse time; the turn re-validates
against the final mode (slash commands can switch to plan)
and actually-loaded skills/memory before the dry-run preview
or any contact/spawn/store; MCP names validate against the
connected registry after connect, before session creation or
model contact (servers shut down cleanly on refusal). An
allowlist naming no MCP tool connects no MCP server (preview
action `skipped_tool_filter`, mirroring the connect gates).
The system prompt names the exact surface and drops todo/task
instructions when those tools are excluded. The filter is
handed to the `task` tool (`TaskTool::with_tool_filter`), so
children keep only the intersection with their read-only
registry and their description/prompt say what they actually
have. The permission gate still applies to remaining tools.
Preview (`tools` object/line) and `--json` session line
(`tools_restricted`/`tools_allowed`) report the surface;
preview MCP names are requested-but-unvalidated (validating
would spawn servers). CLI-only; the shell offers its full
registry as before.
Round 65: reproducibility seed. `SamplingParams` gains
`seed` (0..=2^31-1, `MAX_SEED`/`validate_seed` in core — the
range every OpenAI-compatible endpoint accepts; negative
values are refused because some endpoints read -1 as
"random"). `boc chat --seed <n>` sets it per turn, `seed` in
`config.json` (one of the eight settable scalar keys) is a standing
default the shell also applies, flag-over-config with sources
exactly like temperature/cap, and the shared provider sends
the same `seed` on every call (agent steps, subagent
children, compaction summaries). Unset sends no field:
opt-in only, because some endpoints reject `seed` outright.
A seed requests reproducible sampling; whether identical
replies actually follow is the provider's business (model,
batching, changed context) and is never claimed. Preview and
`--json` session line report `seed`/`seed_source`.
Round 66: reasoning effort. `SamplingParams` gains
`reasoning_effort` (`ReasoningEffort` enum —
minimal/low/medium/high, `parse_reasoning_effort` in core,
exact lowercase only). `boc chat --reasoning-effort <level>`
sets it per turn; `reasoning_effort` in `config.json` (the
eighth settable scalar key, stored as a raw string so a
hand-edited bad level is a named inspection/chat error, not
a config parse failure; `parse_config_reasoning_effort`
parses it, skipped when a flag overrides it so the losing
value is never validated) is a standing default the shell
also applies, flag-over-config with sources like the other
sampling fields, and the shared provider sends the same
`reasoning_effort` on every call (agent steps, subagent
children, compaction summaries). Unset sends no field:
opt-in only, because a non-reasoning model may ignore it or
reject the request. A level asks how much reasoning to
spend; what it changes is the provider/model's business and
no latency/token/quality outcome is claimed. Preview and
`--json` session line report
`reasoning_effort`/`reasoning_effort_source`.
(Round 108 adds the app control this lacked: a Reasoning
picker + `/variant`, below.)

Round 67: appended system prompt. `boc chat
--append-system-prompt <text>` /
`--append-system-prompt-file <path>` (repeatable, argv order
across both forms) append extra instructions to the turn's
fresh system prompt, after the base wording and the loaded
instructions/memory/skills context, under an "Additional
instructions for this turn" heading
(`appended_system_prompt_section` in the CLI; one builder,
`chat_system_prompt_with_tools`, serves turn and preview).
Sections load right after parsing — before a stdin prompt is
consumed and before config/provider/session/image/worktree
are touched — validated non-empty, UTF-8, no NUL, at most
16 sections / 64 KiB total, refused over the cap rather than
truncated; no stdin form. They are per-turn only: the system
prompt is never persisted, so a continued turn without the
flags starts clean, and the stored export contains none of
them. The same section tail is appended to the subagent
child's context extra, so a format/language steer holds for
the child's report; the compaction summary does not get the
sections. Append, never replace: plan mode's read-only
registry/suffix and the permission gate are applied exactly
as before, so appended text cannot grant a tool or an
approval. Preview and `--json` session line report
count/bytes (preview also sources), never content. CLI-only;
the shell/UI have no per-turn control yet.

Round 68: per-turn tool denylist. `boc chat
--exclude-tools <a,b>` (repeatable, exact names) is the
complement of round 64's allowlist: core
`ToolRegistry::retain_excluding` drops the named tools from
the registry the turn builds, everything else — built-ins
and connected MCP tools alike — stays. The CLI models both
as one `ChatToolFilter` (`Allow`/`Exclude`) so validation,
the MCP-connect decision, the system prompt, the preview
and the `--json` session line share one surface: a denylist
always connects MCP (other MCP tools remain, and its MCP
names validate against the connected registry before
session/model, servers shut down cleanly on refusal), the
preview reports `tools: all except …` (`mode: denylist`,
`allowed: null`, `excluded: […]`) and the session line adds
`tools_mode`/`tools_excluded`. A typo'd exclusion refuses
by name at the earliest knowable layer — silently leaving
`bash` registered is the failure the flag exists to
prevent — and an MCP exclusion under `--plan`/`--no-mcp`
refuses because it could never be checked (false
assurance); excluding a local tool plan mode or missing
context already keeps absent is accepted (known-exact name,
absent either way; conditional `load_skill`/`memory_search`
absent from the registry do not fail the post-connect
unknown-name check). It contradicts `--tools`/`--no-tools`.
Children inherit it as the read-only local surface minus
the exclusions (`ChatToolFilter::child_allowlist` handed to
`TaskTool::with_tool_filter`), so delegation cannot widen
it. CLI-only; the shell offers its full registry as before.

Round 69: ephemeral turn. `boc chat --no-save` runs the
whole turn — prompt, transcript, task list, usage — against
core's in-memory `SessionStore::open_in_memory()` instead of
`<config_dir>/sessions.db`, dropped at process exit: no
session is stored and no database file is created if none
exists. The same persist path runs unchanged (it writes to
memory), so compaction/todos/usage bookkeeping behave
identically during the turn and simply do not survive it.
It contradicts `--session`/`--continue` and `--worktree` at
parse time. The preview reports `session.action: ephemeral`
with `saved: false` (create/continue now also carry
`saved`), and the `--json` session/result lines add
`saved: false`; the ephemeral id is stream-local and cannot
be shown or continued afterwards. Honest limit: not a
sandbox — tools still act, hooks still run (with the
ephemeral session id in their context), and an "always"
permission answer still persists to `permissions.json`.
Only the session record is ephemeral. CLI-only; the shell
always persists its sessions as before.

Round 70: explicit turn root. `boc chat --cwd <path>`
resolves the flag first (`resolve_chat_cwd`: relative to the
process folder, canonicalised, existing-folder check) —
before appended sections, the prompt file/stdin, config,
session store or provider are touched — and that folder
replaces the process folder everywhere the turn roots: new
session binding, `--continue` lookup (canonical comparison
via `same_folder`), slash-command and instructions/memory/
skills/hooks discovery, `@mention` expansion, the tool
registry, MCP stdio children and the `--worktree` base
repo. A continued session's binding and a fresh worktree
still outrank it in root selection, which is why it
contradicts `--session` at parse time (the binding would
silently win) while `--continue --cwd` is the useful form.
Relative `--prompt-file`/`--image`/
`--append-system-prompt-file` paths deliberately still
resolve against the process folder: caller-supplied files
vs agent work root. The preview and `--json` session line
report `root` + `root_source` (`chat_root_source`:
`session binding` > `worktree` > `--cwd` >
`current folder`). CLI-only; the shell's project-folder
picker is the desktop equivalent.

Round 71: named session. `boc chat --title <title>` names
the new session at creation (`new_chat_session_title`:
`--title` > worktree name > prompt's first 60 chars, the
last two unchanged when the flag is absent), validated at
parse time by core's `sessions::validate_session_title` —
now the one validator for `rename` and `--title` alike
(trimmed, non-empty, at most `MAX_SESSION_TITLE_CHARS`,
no control characters; the control-character refusal is
new for `rename` too). It contradicts
`--session`/`--continue` (renaming stays its own verb,
never a turn side effect) and `--no-save` (nothing stored
to name) at parse time. The preview and `--json` session
line report `title` + `title_source` (`--title` / `prompt`
/ `worktree name` / `existing session`); the value rides
only when it came from `--title`, because a prompt-derived
title is prompt content, which neither surface echoes.
CLI-only; the shell renames in its sidebar as before.

Round 72: fork-and-run. `boc chat --fork <id-or-prefix>`
resolves the source through the same early path as
`--session`/`--continue` (`resolve_prior_session`, which
now returns a `PriorSession` with a `fork` flag: binding
root, history, task list; archived refused only for
continue-in-place, with the refusal naming `--fork`), so
unknown/ambiguous ids and missing bound folders refuse
before anything runs — but the fork row itself is created
late, at the session-creation point after images, slash
command, MCP connect and tool-filter validation, via
core's atomic full `fork` (`--title` as its title when
given, else the derived `<title> (fork)`; usage not
copied, pin/archive not inherited, worktree binding
shared). History is then re-read from the fork, the task
list seeds from the source (and a cleared list clears the
copy at persist time, as for a continued session), and
usage/prompt/transcript land on the fork only. It
contradicts `--session`/`--continue`/`--worktree`/`--cwd`/
`--no-save` at parse time. The preview reports
`action: fork` (source id/state, `worktree_shared`, prior
count, `title_source` `--title`/`fork` with the derived
value withheld) and creates nothing; the `--json`
session/result lines gain `forked_from` (null on every
other turn). CLI-only; the shell forks from its sidebar
as before.

Round 73: branch from earlier. `boc chat --fork
<id-or-prefix> --upto <n>` passes the count to core's
atomic fork as `keep_messages`, so the branch carries
only the source's first `n` messages and the turn runs
there (`0` = empty branch at the source's binding, full
count = plain fork with the task list; a truncated fork
starts with an empty task list, core's rule, because the
list's state at that point is not recorded). Truncation
and validation happen in `resolve_prior_session`, before
images/MCP/model and before the fork row exists:
`validate_fork_upto` refuses a count past the end (both
counts named) and a boundary that strands an assistant
tool call without its result or keeps a result without
its call — history a provider would reject mid-turn —
naming a count that works instead. `PriorSession` then
carries the kept prefix as `history`, the adjusted task
list, `fork_upto` and `source_messages`, so the preview
(kept/source/dropped, `fork_upto`), the task-list seeding
and the `--json` session/result lines (`fork_upto`, null
otherwise; `prior_messages` is the kept count) all
describe the branch that actually runs. `--upto` without
`--fork` refuses at parse time. CLI-only.

Round 74: deny asks. `boc chat --deny-asks` is the third
ask posture beside the stdin prompt (default) and `--yes`
auto-approve: the CLI's ask callback answers every ask
decision with `AskOutcome::Deny` immediately
(`chat_ask_outcome`: deny-asks > yes > prompt; the parser
refuses `--yes` + `--deny-asks`, and the helper still
fails safe if both were somehow set). No stdin is read and
no `permission_request` line is emitted — nothing waits on
a human — while the denied `tool_result` travels as usual.
Only ask decisions change: the persisted gate still runs
first, so allow rules (and default-allow reads) execute
and deny rules refuse exactly as under `--yes`; hooks and
allowed tools are unaffected, so it is not a sandbox. A
stdin prompt no longer warns about EOF asks. One helper
(`chat_ask_behavior` / `chat_permissions_json`) feeds the
preview's `permissions` object and the `--json` session
line (`deny_asks` + `ask_behavior`), so the two cannot
disagree; `--no-tools` outranks every posture (nothing to
approve) and deny outranks plan mode (the explicit posture
answers if an ask somehow arises). CLI-only; the shell
asks in its modal as before.
Round 75: nucleus sampling. `SamplingParams` gains `top_p`
(0–1, `MAX_TOP_P`/`validate_top_p` in core — NaN/inf
refused like temperature). `boc chat --top-p <0-1>` sets
it per turn; `top_p` in `config.json` (the ninth settable
scalar key, stored as a JSON number) is a standing default
the shell also applies, flag-over-config with sources like
the other sampling fields, and the shared provider sends
the same `top_p` on every call (agent steps, subagent
children, compaction summaries). Unset sends no field:
opt-in only, because some models reject it. Providers
generally advise adjusting temperature or top-p rather
than both; setting both is allowed (fields resolve
independently) and the combination's effect is the
provider/model's business, never claimed. Preview and
`--json` session line report `top_p`/`top_p_source`.
Round 76: repetition penalties. `SamplingParams` gains
`frequency_penalty` and `presence_penalty` (-2..2,
`MIN_PENALTY`/`MAX_PENALTY` + one validator per field in
core — NaN/inf refused like temperature; zero is a real
value, unset is `None`). `boc chat --frequency-penalty
<-2..2>` / `--presence-penalty <-2..2>` set them per turn;
`frequency_penalty` / `presence_penalty` in `config.json`
(the tenth/eleventh settable scalar keys, stored as JSON
numbers, negatives included) are standing defaults the
shell also applies, flag-over-config field by field with
sources like the other sampling fields, and the shared
provider sends both on every call (agent steps, subagent
children, compaction summaries). Unset sends neither
field: opt-in only, because some models reject them. How
strongly a value changes a given model is the
provider/model's business, never claimed. Preview and
`--json` session line report both values + sources (the
session line now inserts its fourteen sampling fields
after the `json!` macro — inlining them crossed
serde_json's macro recursion limit).
Round 77: parallel tool calls. `SamplingParams` gains
`parallel_tool_calls` (`Option<bool>`, exact lowercase
`true`/`false` via core `parse_parallel_tool_calls` — a
tool-calling control grouped with sampling because it
resolves flag-over-config the same way). `boc chat
--parallel-tool-calls <true|false>` sets it per turn
(`false` asks for one tool call per completion, for
models that mishandle parallel calls); `parallel_tool_calls`
in `config.json` (the twelfth settable scalar key) is a
standing default the shell also applies, and `false` is
stored — absent sends no field, `false` sends the ask,
unlike the default-false booleans whose false removes the
key. `ChatRequest::to_json` emits the field only alongside
`tools`/`tool_choice`, so no-tools calls (compaction
summaries, `--no-tools` turns) never carry it, while agent
steps and subagent children sharing the provider do.
Unset sends no field: opt-in only, because some endpoints
reject it. It is a request, not local enforcement — a
provider may ignore or reject it and several calls
returned anyway run as before, never claimed otherwise.
Preview and `--json` session line report value + source
(sixteen sampling fields inserted after the macro now).
Round 78: stop sequences. `SamplingParams` gains
`stop_sequences` (`Option<Vec<String>>` — so the params
struct is `Clone`, no longer `Copy`; the CLI clones it
into the provider and keeps the original for reporting).
`boc chat --stop <seq>` is repeatable up to four
(`MAX_STOP_SEQUENCES`, each at most 256 characters, no
empty/duplicate/NUL — core `validate_stop_sequences`,
verbatim values, nothing trimmed); `stop_sequences` in
`config.json` (the thirteenth settable key, the one
list, set as a JSON array of strings so comma/newline
delimiters are exact; an empty array is refused — unset
stores "no field") is a standing default the shell also
applies. A flag list replaces the config list whole,
never merged; the winner is validated and a losing
invalid config list is not (a flag rescues it, as with
the other fields). `ChatRequest::to_json` emits the
`stop` array whenever the list is non-empty — every
provider call, compaction summaries included, unlike
parallel tool calls. Unset sends no field: opt-in only.
Whether generation halts, and whether the sequence is
excluded from the reply, is the provider/model's
business, never claimed. Preview and `--json` session
line report values + source (eighteen sampling fields
inserted after the macro now).
Round 79: response format. `SamplingParams` gains
`response_format` (`Option<ResponseFormat>`, exact
lowercase `text`/`json` via core `parse_response_format`
— the wire spelling `json_object` is refused as a flag
value; the `json_schema` form is deliberately not
offered as a flag — round 339 applies it as a
trusted provider/model default only). `boc chat --response-format <text|json>` sets
it per turn; `response_format` in `config.json` (the
fourteenth settable key, thirteenth scalar; `text`
stored, distinct from absent) is a standing default the
shell also applies, flag-over-config with sources like
the other fields. `ChatRequest::to_json` emits
`response_format: {"type":"text"|"json_object"}` — but
unlike every other control it is stripped on
compaction-summary calls: `ChatProvider::chat_plain`
(new trait default = `chat(messages, &[])`, so existing
providers keep working; `OpenAiProvider` overrides it
to build the request unshaped, `Arc` forwards it) is
what `maybe_compact` calls, so a summary stays prose
even under a JSON turn and cannot fail on endpoints
that require the word "json" in the prompt. Agent steps
and subagent children carry it. Unset sends no field:
opt-in only. Whether the reply actually parses as JSON
is the provider/model's business, never claimed, and
nothing validates or repairs it. Preview and `--json`
session line report value + source (twenty sampling
fields inserted after the macro now).
Round 80: tool choice. `SamplingParams` gains
`tool_choice` (`Option<ToolChoice>`, exact lowercase
`auto`/`none`/`required` via core `parse_tool_choice`
— a tool-calling control grouped with sampling like
parallel tool calls; the specific-function form is
deliberately not offered, as forcing one named tool
needs registry validation). `boc chat --tool-choice
<auto|none|required>` sets it per turn; `tool_choice`
in `config.json` (the fifteenth settable key,
fourteenth scalar; `auto` stored, distinct from
absent) is a standing default the shell also applies,
flag-over-config with sources like the other fields.
`ChatRequest::to_json` emits `tool_choice` only
alongside `tools` — unset keeps the pre-round-80
`"auto"` there (not an absent field, unlike the
opt-in controls), and no-tools calls (compaction
summaries, `--no-tools` turns) send no field, while
agent steps and subagent children carry the ask. A
non-`auto` choice contradicts `--no-tools` at parse
time, and a resolved config `none`/`required` refuses
there too (`validate_chat_tool_choice`, naming the
rescues; `--tool-choice auto` rescues it), because it
could never reach the wire. It is a request, not
local enforcement — a provider may ignore or reject
it, a call returned under `none` still runs through
the permission gate (`--no-tools` is the absent
form), and `required` applies to every completion,
so a model that keeps calling tools ends at the step
cap, never claimed otherwise. Preview and `--json`
session line report value + source (twenty-two
sampling fields inserted after the macro now).
Round 81: top-k. `SamplingParams` gains `top_k`
(`Option<u32>`, 1–1000 via core `validate_top_k` /
`MAX_TOP_K`; zero refused because endpoints disagree
on whether it disables the pool — unset is how "no
field" is spelled). `boc chat --top-k <n>` sets the
candidate-pool size per turn; `top_k` in
`config.json` (the sixteenth settable key, fifteenth
scalar) is a standing default the shell also applies,
flag-over-config with sources like the other fields,
and an invalid winning config value refuses naming
the key and fix (a flag rescues it). `ChatRequest::
to_json` emits `top_k` whenever set — every provider
call, compaction summaries and pure-chat turns
included, like temperature/top-p. Unset sends no
field: opt-in only, because `top_k` is not in the
OpenAI spec — OpenRouter/vLLM/llama.cpp-style
endpoints accept it, a strict endpoint may reject it.
How a pool size interacts with temperature/top-p on
a given model is the provider/model's business, never
claimed. Preview and `--json` session line report
value + source (twenty-four sampling fields inserted
after the macro now).
Round 82: min-p. `SamplingParams` gains `min_p`
(`Option<f32>`, above 0 and at most 1 via core
`validate_min_p` / `MAX_MIN_P`; zero refused because
it would disable the floor — unset is how "no field"
is spelled; NaN/inf refused as for top-p).
`boc chat --min-p <above 0 to 1>` sets the
relative-probability floor per turn (drop tokens
below that fraction of the best token's probability,
then sample); `min_p` in `config.json` (the
seventeenth settable key, sixteenth scalar) is a
standing default the shell also applies,
flag-over-config with sources like the other fields,
and an invalid winning config value refuses naming
the key and fix (a flag rescues it). `ChatRequest::
to_json` emits `min_p` whenever set — every provider
call, compaction summaries and pure-chat turns
included, like temperature/top-p/top-k. Unset sends
no field: opt-in only, because `min_p` is not in the
OpenAI spec — OpenRouter/vLLM/llama.cpp-style
endpoints accept it, a strict endpoint may reject it.
How a floor interacts with temperature/top-p/top-k on
a given model is the provider/model's business, never
claimed. Preview and `--json` session line report
value + source (twenty-six sampling fields inserted
after the macro now).

Round 83: Experiential Labs preset. `presets()` gains
`experiential-labs` (`https://api.experientiallabs.ai/v1`,
key from `EXPERIENTIAL_LABS_API_KEY` / Settings keyring /
config literal — never bundled) with one static free
model, `deepseek-v4.1-flash-1214-uncensored:free`
(display name "Experiential Labs DeepSeek V4.1 Flash
1214 Abliterated"). `ModelInfo` gains
`max_output_tokens` (published output limit, `None` =
unknown, never guessed; `parse_models_response` also
reads it from `max_output_tokens` /
`top_provider.max_completion_tokens`), so the model
carries context 655360 + max output 128000 through
(round 216: lowered from 393216 — Nibal's tested
OpenCode config found 128000 works with GitHub MCP
while 131072/393216 fail with free-provider 429s)
`boc models` (human + JSON), the shell picker and the
DEMO list. It is a free promo currently extended
to Friday 2026-12-18 unless Experiential extends
it again (round 200 wording update) — permanence
and per-account limits are not promised anywhere,
and busy-provider refusals/429s can occur. The route's reasoning variants are
low/high/max only, so `ReasoningEffort` gains `Max`
(`--reasoning-effort max`, config `max`) and core
`guard_sampling_for_preset` runs in CLI and shell
before anything is stored/contacted: a minimal/medium
effort from flag or standing config is refused by
name with the fix for the winning source (never
silently mapped), and `parallel_tool_calls` is
stripped (source reset to unset, CLI warns) so
previews/session lines report what will be sent. The
provider builder/request path strips both again as a
wire-safety net keyed on the client's preset id, so
even a caller that skips the guard cannot put either
field on the wire to this preset — proven by an E2E
mock-HTTP test (medium + parallel asked for, neither
sent; max sent, parallel still absent). Other presets
are untouched by the guard.

Round 87: thinking kept and shown. `Message` gains
`reasoning: Option<String>` (serde-default, skipped when
`None`, so older stored payloads load and plain messages
serialize byte-identically). The SSE parser's accumulated
`reasoning_content`/`reasoning` fragments and a
non-streaming body's reasoning field now land on the
assistant message instead of being dropped at `finish`;
blank-only reasoning stores `None`. The shell needs no
change: it already persists the returned transcript and
forwards `reasoning_delta` events. The UI streams deltas
into a plain-text Thinking block (open live, folded when
text/a tool call/done/error ends the step), re-renders
stored reasoning collapsed on reload (including
reasoning-only tool-call rows), and `/thinking` (palette
too, custom-command precedence as for every built-in)
toggles visibility as a local display preference —
storage is unaffected. `boc chat --thinking` brackets
each step's reasoning on stderr (stdout reply-only;
preview reports it; `--json` already carried the deltas
and now `done.reasoning`). Exports carry it: Markdown
folds a fenced `<details>` block, JSON round-trips the
field, import caps it at the per-message content limit
and strips it off non-assistant rows. Display/storage
only: `message_to_wire` omits reasoning (echoing it back
is provider-specific — some endpoints want
`reasoning_content` on tool-call continuations, others
reject unknown fields — and neither behaviour is
claimed), session search does not index it, and the
compaction token estimate excludes it because it is not
part of the next request. Subagent-child reasoning is
not stored on the parent transcript; it travels only in
the nested `subagent`/`--json` events.

Round 88: composer prompt history. Every non-blank submit
(prompt, `!shell`, slash command) is recorded verbatim in
UI state — consecutive duplicates once, capped at 50 —
and plain ArrowUp/ArrowDown recall it like a shell, with
a `History n/m` indicator while navigating. Up fires only
with the caret on the first line and Down only on the
last, so multiline caret movement is untouched; the
@mention menu's arrow handling runs first; modifier
arrows are left alone. The first Up stashes the unsent
draft and Down past the newest entry restores it;
editing a recalled entry never rewrites history
(navigating away discards the edit, as in a shell).
**In-memory only, deliberately:** history is never
written to localStorage or disk — a prompt can contain a
secret — so it resets on restart; the stored session
transcript (with edit/regenerate) is the durable record.
UI-only: no core, CLI or shell change (shell still
uncompiled on this VM — missing webkit2gtk/gtk).

Round 89: slash-command autocomplete. Typing `/` at the
start of the composer opens a menu over the same command
set the palette offers — `BUILTIN_SLASH` built-ins (with
one-line descriptions) plus the backend's Markdown
custom/plugin commands (description, argument hint, mode
and source shown) — filtered by name as you type, prefix
matches first, capped at 12. It mirrors the @mention
menu's contract (listbox/option roles,
`aria-activedescendant`, arrows move, Enter/Tab or
mousedown picks, Esc closes) and its keys win over
prompt-history recall and Enter-to-send, while Shift+Tab
still toggles Plan/Build. Picking only fills the composer
with `/name `, keeping already-typed arguments — it never
runs the command. A custom command hides its built-in
name twin (the `runBuiltinSlash` precedence rule), `//`
opens no menu (literal-prompt escape), a slash mid-prompt
is text, and the custom list refreshes on menu open.
UI-only: no core, CLI or shell change (shell still
uncompiled on this VM — missing webkit2gtk/gtk).

Round 93: reflex slash actions. `/retry`, `/fork [title]`,
`/rename <title>`, `/usage`, `/cost`, `/theme
[system|light|dark]` and `/copy` join `BUILTIN_SLASH`, so
autocomplete, the palette and the queue refusal pick them up
from the one list, and `runBuiltinSlash` calls the existing
handlers (`regenerateMessage` on the latest user message,
`forkSession` — title argument only when given, so the
sidebar fork's argument shape is unchanged — `renameSession`,
`openUsage`, `applyThemePref`/`toggleTheme`, `copyText`).
They used to be sent to the model as prompts. Argument
refusals are strict and name the usage; titles over 200
characters are refused rather than silently truncated by
the shell; retry/fork/copy refuse mid-turn. `/copy` copies
raw Markdown: the exact source is kept in
`dataset.content` on assistant messages (set at render and
again when a streamed bubble finalizes via
`rememberAssistantContent`), error and empty bubbles are
skipped, and reasoning is not included. Custom Markdown
commands keep precedence. UI-only: no core, CLI or shell
change (shell still uncompiled on this VM — missing
webkit2gtk/gtk).

Round 94: tool-details toggle. `/details` joins
`BUILTIN_SLASH` (autocomplete, palette, queue refusal and
custom-command precedence from the one list) and
expands/collapses every tool card's Arguments/Output at
once; `/details on|off` (show/hide/expand/collapse too) are
explicit, junk is refused (round 146: status added,
unknown words unrepeated, explicit verbs re-apply to
every card and act immediately mid-turn).
The preference persists as `boc.showToolDetails` (default
collapsed, as before), so `renderToolCard` starts new cards
in that state and it survives relaunch. `setToolCardOpen`
is the one place that sets body visibility, the `open`
chevron class, `aria-expanded` and the head title, so they
cannot drift; cards with no body are skipped, not counted.
A manual click overrides just that card, and
`updateToolCard` now preserves the card's own open state
when its result arrives instead of snapping back to the
preference. Display only — nothing is stored in the
session. UI-only: no core, CLI or shell change (shell
still uncompiled on this VM — missing webkit2gtk/gtk).

Round 95: find in this session. Ctrl+F / `/find [text]`
(joins `BUILTIN_SLASH`, palette entry too) opens a find bar
above the composer; `runFind` TreeWalks the rendered
transcript's text nodes and wraps literal, case-insensitive
matches in `<mark class="find-hit">` (current hit stronger),
skipping chrome (message heads, code/tool section labels,
summaries, buttons) and reasoning hidden by `/thinking`.
Collapsed tool/reasoning/compaction sections are searched,
and `stepFind` opens the section containing the current hit
(`setToolCardOpen` / `details.open`) and scrolls it to
centre; Enter/Shift+Enter/F3 step with wrap-around. Hits
cap at 500 with the count marked truncated. Esc closes and
unwraps every mark (dialog → find → diff → terminal →
stop), `selectSession` closes it, and stepping after a
re-render dropped highlighted nodes re-runs the search.
Display only; the query is never stored. UI-only: no core,
CLI or shell change (shell still uncompiled on this VM —
missing webkit2gtk/gtk).

Round 96: per-session composer drafts. Unsent text and staged
images used to carry across a session switch, so a draft
could be sent into the wrong session/project. `selectSession`
now swaps the composer on a real switch (`stashComposerDraft`
under the old id, `restoreComposerDraft` for the new one;
same-session reloads skip it): the stash reads the composer
as it stands, so a sent/queued prompt overwrites its draft
with blank and cannot resurrect, and staged attachments
travel with their session. `state.composerDrafts` caps at 20
(most recently stashed kept — images can be 5 MiB each),
`deleteSession` drops the deleted session's draft (clearing
the composer if it was active), and the sidebar shows a
localised *draft* badge on other sessions holding one.
In-memory only, like prompt history and the queue — never
stored, resets on restart. UI-only: no core, CLI or shell
change (shell still uncompiled on this VM — missing
webkit2gtk/gtk).

Round 97: jump-to-latest. `setActivity` used to call
`scrollMessages(true)` and `renderMessage` forced the bottom
for every role, so any reasoning/tool event yanked a reader
who had scrolled up back down. Now `scrollMessages(force)`
follows only when forced or `nearBottom()` (120px); otherwise
it sets `state.unseenBelow` and `updateJumpLatest` shows the
`#jump-latest` pill over `#messages-wrap` — accent "New
activity" when unseen, plain "Latest" when merely scrolled
away from a scrollable transcript. Force is reserved for the
reader's own acts (sending a prompt — `renderMessage` forces
only for role `user` — opening a session via
`renderTranscript`, clicking the pill / palette Jump to
latest); compaction dividers no longer force either. Scroll
and resize listeners keep the pill honest, reaching the
bottom clears the flag, labels are localised EN/AR, and
nothing is stored. UI-only: no core, CLI or shell change
(shell still uncompiled on this VM — missing
webkit2gtk/gtk).

Round 98: per-message Copy. `/copy` (round 93) reads the
last non-error assistant bubble's `dataset.content`; earlier
replies and all prompts had no copy path. `renderMessage`
now keeps the exact source on every bubble (user included)
and appends a `messageCopyButton` to the existing
hover/focus `.msg-actions` row (beside Edit/Regenerate on
user messages): the click copies `dataset.content` verbatim
— raw Markdown for a reply (reasoning is a separate block,
never part of it), the prompt as typed (images/mention chips
are not text). `refreshMessageCopy` hides the button while
the content is empty/whitespace and hides the whole row
when nothing in it applies, so a streaming bubble gains
Copy only when `rememberAssistantContent` finalizes it and a
reasoning-only step never offers one. Labels are EN/AR and
relabelled in `applyLocale`. Clipboard/display only; `/copy`
semantics unchanged. UI-only, no core/CLI/shell change
(shell still uncompiled on this VM — missing
webkit2gtk/gtk).

Round 99: prompt navigation. `jumpToPrompt(dir)` collects
`.msg.user` bubbles and judges position from the current
scroll top (rect-based `topOf`, so container padding or
positioning cannot skew it; an 8px epsilon means the prompt
already at the top is stepped past, not re-landed on).
Alt+ArrowUp/Down in the document key handler (no Ctrl/Cmd/
Shift, inert while a modal or permission prompt is up) and
Previous/Next prompt palette actions call it; plain arrows
keep composer prompt history. The target gains
`.prompt-target` (accent outline, removed from every other
prompt), the transcript scrolls to it, `updateJumpLatest`
keeps the pill honest, and the position is announced via
the sr-announcer. Ends and the empty session toast instead
of wrapping; labels EN/AR. Display only, focus untouched,
nothing stored. UI-only: no core, CLI or shell change
(shell still uncompiled on this VM — missing
webkit2gtk/gtk).

Round 100: session cycling. `visibleSessions()` is the one
list both `renderSessions` and cycling walk — `sortSessions`
order (pinned first, archived last) with archived hidden
unless the toggle is open, the active session always
included — so the keys can never land on a session the
sidebar is hiding, and the two cannot drift.
`cycleSession(dir)` wraps with modular arithmetic (an
active id missing from the list starts from the nearer
end), refuses mid-turn/permission/rename, and switches via
`selectSession`, inheriting the round 96 draft swap, queue
badges and reload unchanged. Presses chain on
`state.sessionCycleChain` (`.then(step, step)`, so a failed
step does not poison the chain) and each step re-reads
`state.activeSessionId`, so rapid presses step repeatedly
instead of racing transcript loads. Ctrl/Cmd+Alt+ArrowUp/
Down in the document key handler (inert over modal/
permission; plain Alt+arrows remain round 99 prompt nav)
and Previous/Next session palette actions call it; the
landed title/position is announced via the sr-announcer
(EN/AR) and focus returns to the composer. Nothing new is
stored. UI-only: no core, CLI or shell change (shell still
uncompiled on this VM — missing webkit2gtk/gtk).

Round 101: pin/archive slash actions. `/pin` `/unpin`
`/archive` `/unarchive` join `BUILTIN_SLASH` (autocomplete,
palette, queue refusal and custom-command precedence from
the one list) and apply to `activeSession()` only. They are
explicit set, never toggle: `togglePinSession`/
`toggleArchiveSession` were split into `setPinSession(s,
pinned)`/`setArchiveSession(s, archived)` with the sidebar
buttons toggling through them, so `/pin` on a pinned
session toasts already-pinned and calls nothing instead of
unpinning it. Arguments, no active session and an open
sidebar rename refuse by name; `/archive` also refuses
mid-turn/permission because archiving the open session
switches to the next active one (the existing
`setArchiveSession` behaviour), while pin/unpin/unarchive
never switch. Never-both semantics are core's (pinning
unarchives, archiving unpins; the returned DTO is
authoritative). Palette actions label from current state
(EN/AR) and call `runBuiltinSlash`, so every guard applies
there too. UI-only: no core, CLI or shell change (shell
still uncompiled on this VM — missing webkit2gtk/gtk).

Round 102: delete by typing. `/delete` joins `BUILTIN_SLASH`
(autocomplete, palette, queue refusal and custom-command
precedence from the one list) and applies to `activeSession()`
only, refusing arguments (another session is a sidebar job; a
typo must never widen what gets deleted) and no-session by
name. It calls the same `deleteSession(s)` as the sidebar
button, and the guards moved into that shared handler so
neither surface can bypass them: a known-missing
`delete_session` command refuses before the confirm, deleting
the open session mid-turn/permission refuses (the running turn
writes back to that session row), a rename of that session in
progress refuses, and after the confirm (Cancel focused,
`/archive` named as the reversible alternative, worktree
checkout/branch staying on disk) the session's existence and
the mid-turn state are re-checked before `delete_session` is
invoked. Queued prompts bound to the session are counted into
the confirm text and dropped only on the success path (with
the count toasted); cancelling or a failed delete keeps them,
as it keeps the session and its draft. Palette action
localised EN/AR, calling `runBuiltinSlash("/delete")`. UI-only:
no core, CLI or shell change (shell still uncompiled on this
VM — missing webkit2gtk/gtk).

Round 103: stop by typing. `/stop` joins `BUILTIN_SLASH`
(autocomplete, palette and custom-command precedence from the
one list) but breaks the queue rule on purpose: `queueSubmit`
matches exact `/stop` (no arguments, no custom-command clash)
before the permission-pause refusal and runs it immediately
through `runBuiltinSlash` -> the shared `stopTurn`, because
refusing it like the other built-ins would tell the user to
wait for the very turn they want to end, and stopping closes a
waiting permission prompt with its turn. `/stop` with arguments
refuses in both the queue and idle paths (text kept in the
composer mid-turn); every other built-in still refuses to
queue. The slash case names already-stopping and a running
`!shell` (sending but not turn-in-flight — no backend stop)
instead of `stopTurn`'s generic nothing-running toast; idle
`/stop` keeps that toast. Palette Stop current turn is
localised EN/AR with an Esc · /stop hint and still only
offered mid-turn; the mid-turn composer hint names /stop.
UI-only: no core, CLI or shell change (shell still uncompiled
on this VM — missing webkit2gtk/gtk).


Round 104: strict slash arguments. The older no-argument
built-ins (`/new` `/clear` `/models` `/model` `/sessions`
`/resume` `/undo` `/redo` `/diff` `/terminal` `/settings`
`/mcp` `/export` `/help`) ignored `rest` entirely, so
`/undo typo` undid an edit and `/new draft words` started a
session and dropped the words. `runBuiltinSlash` now checks a
`NO_ARG_SLASH` map (name -> what it would do) after the
custom-command precedence check and before the switch: a
non-empty `rest` toasts a refusal naming the command, the
action and the ignored text, and returns handled with no
handler reached. Argument-taking built-ins keep their own
handling, exact commands and palette entries (which run the
bare form) are unchanged, and the mid-turn queue refusal is
untouched. UI-only: no core, CLI or shell change (shell
still uncompiled on this VM — missing webkit2gtk/gtk).

Round 105: slash typo guard. A near-miss unknown slash
(`/modles`, `/delet`, `/stopx`) cleared the composer and
failed at the backend as an unknown command, or queued
mid-turn and failed after the turn. `refuseSlashTypo` now
runs in the idle submit handler before the composer clears
and in `queueSubmit` after exact `/stop` but before the
permission refusal: a name within a small Damerau edit
distance of a known built-in/custom command (transposition
= one edit; limit 1 up to four characters, else 2), or a
unique prefix of one, toasts a did-you-mean and returns
handled with the text kept in the composer. Exact names,
far unknowns (the backend's fresh discovery is
authoritative — the UI list can be stale), paths and the
`//` escape are untouched; the slash menu's no-match state
uses the same suggestion. UI-only: no core, CLI or shell
change (shell still uncompiled on this VM — missing
webkit2gtk/gtk).

Round 106: remember by typing. `/remember [--user|--project]
<note>` joins `BUILTIN_SLASH` (autocomplete, palette and
custom-command precedence from the one list) and calls the
same `add_memory` shell command as the Settings form, through
one shared `addMemoryNote` (same toasts, refreshed listing,
unknown-command probe) — before this, saving a fact from the
composer meant a model turn hoping for the gated `remember`
tool, which Plan mode excludes entirely. Typing the note is
the consent (the Settings/`!shell` rule); the agent's tool
stays gated. `parseRememberSlash` is strict and leading-only:
scope flags count only at the start (a `--locked` inside the
note stays note text), unknown/duplicate/conflicting leading
flags and empty or over-1000-char notes (core's
`MAX_NOTE_CHARS`) refuse by name before anything is written,
and `--` makes a leading `--word` literal — mirroring
`boc memory add`'s refusals without its anywhere-flag
removal, which would eat words out of prose. The palette's
Add a memory note… fills the composer instead of opening
Settings (the form stays). DEMO `add_memory` now persists
notes for the page and dedupes exact repeats like core
`append_memory`, instead of always reporting `added: true`
into a throwaway clone. UI-only: no core, CLI or shell
change (shell still uncompiled on this VM — missing
webkit2gtk/gtk).

Round 107: connect by typing. `/connect [provider|mcp]`
joins `BUILTIN_SLASH` (autocomplete, palette and
custom-command precedence from the one list) and opens
Settings at the named provider's password field —
`parseConnectSlash` resolves ids, labels and short aliases
(`zen`, `experiential`, `endpoint`, …) case/space/underscore-
freely, `custom` targets the endpoint form, `mcp` the MCP
catalog, and no argument the API keys section;
`openConnectProvider` awaits `openSettings` (which re-renders
the key fields) before scrolling the field to centre and
focusing it. It connects nothing by itself — saving a key to
the OS keyring or setting the provider env var does — and
the toast says so. An unrecognised argument refuses without
being repeated: the likeliest such argument is a pasted API
key, and echoing it into a toast (or letting it reach prompt
history / a model) is the failure being prevented; the
handler accepts, stores and sends no key. Palette Connect a
provider… fills the composer. UI-only: no core, CLI or shell
change (shell still uncompiled on this VM — missing
webkit2gtk/gtk).

Round 108: reasoning variant picker. `reasoning_effort` was
settable by CLI flag (round 66) and standing config, and the
shell applied the config value, but the app itself had no
control. A Reasoning picker in the composer footer beside
the model (Default (config) / minimal / low / medium / high
/ max, EN/AR label) plus `/variant [level|default]` (alias
`/effort`, in `BUILTIN_SLASH`; palette entries only for
levels the selected model can take) now send
`reasoningEffort` on send/edit/regenerate; the shell parses
it with core `parse_reasoning_effort` and resolves it
flag-over-config (`SamplingSource::Flag`), skipping
validation of the losing config value exactly like the CLI
flag, so the picker is also the way past a broken standing
level. Default/absent sends no UI choice — config/provider
default applies unchanged, and `/variant off|none` refuses
saying Default does not suppress a configured level. The
choice persists as `boc.reasoningEffort`, validated against
the level list on load. Experiential Labs guard (round 83)
is mirrored in the UI: minimal/medium options are disabled
while such a model is selected, `parseVariantSlash` refuses
them by name (never mapped), and switching to that preset
with one chosen resets to Default with a toast
(`refreshReasoningEffort`, called from `updateModelMeta`);
the shell/core `guard_sampling_for_preset` still refuses
before anything is stored if a custom command's frontmatter
model switches preset behind the picker, and its fix wording
now names the picker as well as the CLI flag.
`parallel_tool_calls` remains never sent to that preset.
DEMO mirrors the guard in send/edit/regenerate and
`?scene=variant` exercises medium-set → switch-reset →
medium-refused → max-set through the real handlers. The
shell parameter is contract-tested only — shell still
uncompiled on this VM (missing webkit2gtk/gtk). Footer
layout: model select max-width 300→240px and the context
span no longer repeats the provider (already the optgroup),
so picker + context + Plan/Build fit one row.

Round 109: language by typing. `/language [en|ar]` (alias
`/lang`, in `BUILTIN_SLASH`; palette entries per language,
current marked) calls the same `applyLocale` as the
Settings → Language buttons — persisted `boc.locale`,
`lang`/`dir` flip, chrome retranslated in place — instead
of going to the model as a prompt. `parseLanguageSlash` is
pure and test-extracted: `en`/`english`/`ar`/`arabic`/
`العربية` parse, no argument reports the current language
and the chrome-only scope (never toggles), `rtl`/`ltr`
refuse (direction follows the language), and any other
language refuses naming the only two that exist, pinned to
`ui/i18n.js` `LOCALES`/`RTL_LOCALES` by test so the parser
cannot promise a language the UI does not ship. Content
(replies, tool output, titles) is not translated and
code/diff/terminal stay LTR, as before. `?scene=language`
exercises report → `/language fr` refused → Arabic flip →
already-Arabic through the real handler. UI-only: no core,
CLI or shell change (shell still uncompiled on this VM —
missing webkit2gtk/gtk).

Round 110: settings by section. `/settings [section]` and
`/permissions` (both in `BUILTIN_SLASH`; palette entry
Permission rules, EN/AR) open Settings scrolled to one of
its eleven headings instead of the top of one long scroll —
`/settings` had refused every argument since round 104 and
`/permissions` went to the model as a prompt.
`parseSettingsSlash` is pure and test-extracted:
`SETTINGS_SECTIONS` maps canonical names and aliases
(`memory`/`skills`/`hooks` → project context, `rules` →
permission rules, `api keys`, `endpoint`, `keyboard`,
`voice`, `setup`) to heading ids, every id pinned to
`ui/index.html` by test; no argument is the plain open,
an unknown section refuses without being repeated (the
`/connect` pasted-key rule) and opens nothing.
`openSettingsSection` awaits the same `openSettings` as
every other path, then `scrollIntoView` on the heading —
scrolling only, and the toast says opening changes
nothing by itself. `/permissions` then took no argument
(round 154 adds `status|show|hide|close`): a tool name
would look like a filter or a rule change and is
neither, and still refuses unrepeated. `/settings` left the round-104 `NO_ARG_SLASH`
guard (thirteen remain; the slash-strict DEMO scene's
fifth example is now `/mcp x`). `?scene=settings-section`
exercises unknown-section refusal → `/permissions bash`
refusal → `/permissions` opening at the rules through the
real handler. UI-only: no core, CLI or shell change
(shell still uncompiled on this VM — missing
webkit2gtk/gtk).

Round 111: tasks by typing. `/tasks [show|hide]` (alias
`/todos`, both in `BUILTIN_SLASH`; palette Toggle task
panel hints `/tasks`) shows/hides the task panel instead
of going to the model as a prompt — it was a top-bar
button and a palette entry only. `parseTasksSlash` is
pure and test-extracted: no argument toggles, `show`/
`hide` (plus `on`/`off`/`expand`/`collapse`/`open`/
`close`) are explicit, and anything else refuses without
being repeated. `setTaskPanel(open, announce)` is the one
switch shared by the slash handler, the palette and the
Tasks button (the button stays silent unless the list is
empty): opening uncollapses the list, reports progress
from `state.todos`, and an empty list stays hidden until
the agent writes one. Display only — the stored list is
agent-maintained (`todo_write`) and read-only here, so an
edit-shaped argument refuses and names the prompt route;
hiding changes nothing stored. `?scene=tasks-slash`
exercises edit-refusal → hide → show through the real
handler. UI-only: no core, CLI or shell change (shell
still uncompiled on this VM — missing webkit2gtk/gtk).

Round 112: model by typing. `/model [name|id]` and
`/models [name|id]` (palette Switch model by name… fills
the composer) pick a model by typing it instead of only
the footer picker/palette search — `/model deepseek` was
refused as a no-argument built-in since round 104; both
names left that guard (eleven remain), bare still opens
the picker. `resolveModelSlash(rest, models)` is pure and
test-extracted: exact id, exact model part, exact display
name, then a unique all-tokens match over
id/part/name/provider, separators forgiven — against
`state.models`, the list the picker already shows, so
nothing is fetched, no provider is added and no key is
checked (a missing key surfaces on send; the toast says
so, and that the switch applies to the next turn).
Ambiguous matches list up to five candidates and change
nothing; unknown arguments refuse without being repeated
(the `/connect` pasted-key rule); an add-a-key placeholder
(empty model part) refuses instead of selecting a
non-model. `selectModel` is the one switch shared by the
slash handler and the palette's model entries (the picker
fires `change`): it persists only the model id
(`boc.model`), refreshes meta, and folds the Experiential
Labs reasoning reset (minimal/medium → Default, low/high/
max only, never mapped) into its toast instead of letting
`refreshReasoningEffort`'s toast be overwritten.
`?scene=model-slash` exercises ambiguous → unknown →
placeholder refusals → `/model deepseek` switch + reset
through the real handler. UI-only: no core, CLI or shell
change (shell still uncompiled on this VM — missing
webkit2gtk/gtk).

Round 113: search by typing. `/search [text]` (palette
Search all sessions for… fills the composer) runs the
sidebar full-text search from the composer instead of
going to the model as a prompt — it was the sidebar box
(Ctrl+O / Ctrl+Shift+F) and a palette entry only, and
`/sessions` could only focus the empty box.
`parseSearchSlash` is pure and test-extracted: no argument
focuses the box with the old query selected, text is the
query verbatim (never flags — `/search --locked` searches
for that word), and a quotes-only query (no searchable
term, which core would answer with no hits) or one over
500 characters refuses and changes nothing.
`openSessionSearch(query)` is the one opener shared by
`/search`, `/sessions`, both chords and the palette: it
unhides the sidebar first (`.sidebar-hidden` removed,
`.sidebar-open` added at ≤900px where the sidebar is
hidden by default — Ctrl+Shift+F, the palette entry and,
on narrow windows, `/sessions` used to focus the input
inside a hidden sidebar), then either sets the box text
and searches through the same debounced
`onSessionSearchInput` → `search_sessions` (limit 50)
path as typing, or focuses/selects the existing query.
Scope is exactly the sidebar search: titles, project
paths and message bodies (tool calls/results included,
stored system messages excluded), archived sessions
included and flagged, substring terms ANDed across a
session with quoted phrases kept together; `/find` stays
in-this-session. Adding `/search` made the round-105 typo
guard suggest it for `/arch` (edit distance 2) instead of
`/archive`, so `slashSuggestion` now checks a unique
prefix before edit distance. `?scene=search-slash`
exercises hidden-sidebar term-less refusal →
`/search "trailing commas"` unhide + verbatim query +
rendered mock hit through the real handler. UI-only: no
core, CLI or shell change (shell still uncompiled on
this VM — missing webkit2gtk/gtk).

## Custom agents (round 216, parity audit)

`docs/PARITY.md` audits 44 OpenCode features (15 present /
22 partial / 7 missing). The highest-value gap closed this
round: Markdown custom agents in core `agents`
(`crates/core/src/agents.rs`) — discovery `.boc/agents` >
`.opencode/agent` > `.opencode/agents` > config `agents/`,
first name wins, symlinks/hidden/oversized skipped with
errors collected, strict frontmatter
(description/mode/model/temperature/top_p/steps/disable/
hidden; unsupported keys, including `permission:`/`tools:`
maps, warn by name and are not applied — the normal
permission gate still decides). CLI: `boc agents [list]
[--json]` (list JSON omits prompt bodies), `boc agents show
[--json] <name>`, `boc chat --agent <name>` (prompt as first
appended section, this turn only, never stored; steps cap;
temperature/top_p flag > agent > config with source
`agent`; model only with `--default`). Also this round:
`boc import` accepts JSONC and v2 `providers`/`mcp.servers`
shapes, and the Experiential Labs output limit is 128000.
Missing yet: desktop picker, `@mention` invocation,
JSON-config agents, built-in override.

## Per-agent permissions/tools (round 217)

`permission:` / `tools:` frontmatter maps parse in core
`agents` (block/flow/scalar, nested pattern maps, OpenCode
aliases, MCP names and globs, last match wins, unknown keys
warn by name, pattern text never echoed into warnings or
previews). The permission map becomes
`permissions::PermissionOverlay` on the persisted gate for
the turn only — never saved. Trust boundary: project agents
tighten-only (stricter of base/overlay), config-dir agents
may loosen; overlay deny beats `--yes`. `tools: false`
removes the tool from the CLI turn registry after MCP
connect (disabling every MCP tool skips connecting),
narrows the `task` child allowlist, and the child's
rules-only gate carries the same overlay
(`TaskTool::with_permission_overlay`). `--tools` naming an
agent-disabled tool refuses before the dry-run preview.
Desktop still has no custom agents (shell uncompiled on
this VM).

## Subagents, task list, undo

- **Subagent (`task` tool, core `subagent`).** The shell/CLI register
  it per turn with the parent's provider shared as
  `Arc<dyn ChatProvider>`, so the child runs on the same
  endpoint/model/key. The child is a real `AgentLoop` in plan mode
  over a registry filtered to read-only built-ins
  (`read_file`/`search`/`git_status`/`git_diff`) — todo tools and
  `task` itself are removed, MCP tools are never registered, and the
  plan-mode guard refuses anything else before the gate. Round 244:
  the built-in `explore`/`scout` children additionally register
  `web_fetch`/`web_search` through the registry's plan-allow list
  (Scout drops `load_skill`/`memory_search`); every web call is
  gated, with the parent turn's approval gate as final authority
  for egress (child deny never prompts, forwarded prompts
  serialize). Generic/custom children stay web-free. Depth is
  exactly one by construction. Round 290: the effective
  OpenCode `subagent_depth` (merged config: trusted/user
  layers later-wins, project may only lower, above 1 warns
  and caps at 1) installs on the task tool per turn; at 0
  CLI + desktop leave the tool unregistered, correct the
  system prompt, and refuse mentioned/command-subtask
  children before storage or provider contact, with the
  core tool refusing every launch as a backstop. Round 291:
  the effective OpenCode `attachment.image` limits (merged
  config: trusted/user field-for-field, project tighten-only,
  OpenCode defaults for unspecified fields once configured)
  gate image attachments in CLI + desktop before storage or
  provider contact; dimensions come from the image header
  (no decoding) and an oversized image refuses by name —
  there is no resize codec here, stated in the refusal;
  unconfigured keeps the built-in byte caps alone. Round 292:
  the native V2 spelling `media.image` merges through the same
  validator (valid media field wins over `attachment` within a
  layer, invalid overrides nothing, project media tighten-only,
  sources name the key). Round 293: the native
  V2 home `experimental.subagent_depth` merges
  through the same validator (valid experimental
  value wins over the top-level spelling within
  a layer, invalid overrides nothing, project
  experimental tighten-only, sources name the
  key; default stays 1, above 1 caps). Round 351:
  the tool accepts OpenCode's `subagent_type`
  spelling of `agent` (both together must agree
  or refuse by name), `tool_detail` pins the
  `permission.task` resource to the normalized
  subagent type (generic as `task`; policy denies
  checked on either spelling; the desktop modal
  shows the description beside the type, display
  only), and `background: true` / non-empty
  `session_id`/`task_id` continuations refuse by
  name un-echoed — background and
  continue-in-place children stay parked, never
  silently reshaped into a foreground fresh
  child. Round 294:
  the native V2 `permissions` array (ordered
  `{action, resource, effect}` rules) merges in
  every config layer and per agent (JSON +
  Markdown frontmatter list) through the same
  overlay as the V1 `permission` map — map first,
  array after it, last match wins in-layer,
  project tighten-only, actions mapped to gate
  names (`shell`/`subagent`/`edit`/`glob`/`grep`,
  flattened MCP actions matched exactly),
  unapplied actions (`external_directory`,
  `execute`, …) warned by name, resources never
  echoed; V2's allow-all base policy is not
  adopted. Round 295: a native V2 provider entry
  (`package`, `settings.baseURL`/`apiKey`, `env`
  credential names, per-model `disabled`) merges
  from trusted layers and imports, valid V2
  winning over v1 spellings in-entry, a model
  disable in any trusted layer sticking and
  removing the model from built-in/config lists
  alike; other `settings` keys and provider
  `body`/`canonical`/`compatibility`/`discovery`
  warn by name as not applied, and a non-OpenAI
  chat package with no endpoint is skipped by
  name (kept as a named proxy override with one). Budgets: `max_steps` default 15
  (cap 30), timeout default 300s (cap 600s), prompt/report caps; a
  child that fails or times out returns an error carrying its
  partial findings. Child events forward through a sink as
  `subagent` agent-events (`{task_id, description, event}`). The
  tool declares read-only (plan mode may delegate), but the
  permission defaults ask before the first delegation because it
  spends model calls; "always allow" persists. **Parallel:** the
  parent loop executes a consecutive run of read-only `task` calls
  in one step concurrently (`MAX_PARALLEL_TASK_CALLS` = 4 at a
  time, chunked); approvals are collected sequentially first (one
  prompt at a time, an always-allow answer persists before the
  next check), `ToolCall` events for the run emit up front, and
  results/messages land in issued order. Any other tool breaks
  the run, and every non-`task` call still executes sequentially
  in order. A barrier-based test proves children overlap; a
  counting gate proves approvals do not.
- **Task list (core `todos`).** `todo_write` replaces the whole
  checklist (validated: non-empty one-line items, at most one
  `in_progress`, caps on count/length; status/priority aliases
  tolerated, unknown values reported back). Both todo tools declare
  read-only — they mutate only in-memory checklist state — so plan
  mode can lay out its plan, and the permission defaults allow them.
  Round 352: arguments are strict (unknown/conflicting keys
  refuse by name un-echoed; unknown status/priority values are
  not echoed; content/id are one line) and the permission
  detail is a count (`todo_write (N item(s))`), never the
  contents — `todowrite` is non-granular in OpenCode.
- **Strict tool shape + pinned gate resources (round 353).**
  `read_file`/`write_file`/`edit_file`/`apply_patch`/
  `load_skill`/`remember`/`memory_search` refuse unknown
  keys, junk fields and disagreeing alias spellings by
  argument name (values never echoed, nothing changed on
  a refusal; agreeing spellings unchanged) — `append`
  cannot silently overwrite, a junk skill `resource`
  cannot silently load the whole skill, a junk memory
  `scope` cannot silently default to project memory.
  `agent::tool_detail` pins their gate resources:
  skill name, remember scope only (the desktop modal
  appends the note display-only; the CLI prompt shows
  full arguments), memory query, and every distinct
  target-path spelling (both patch spellings' paths) —
  never a `description` label or the arguments JSON.
  The registry shares one `TodoStore` with the shell, whose listener
  persists each update (`session_todos` table, cascade-deleted with
  the session) and emits the live `todos` event. Exports include
  the list (Markdown section / JSON `todos` field).
- **Strict shape + pinned resources, remaining tools (round 354).**
  `search`/`glob`/`grep`/`git_status`/`git_diff`/`bash`/
  `web_search`/`lsp_diagnostics` refuse unknown keys, junk
  fields and disagreeing spellings by argument name (values
  never echoed, nothing run on a refusal; documented shapes
  and numeric clamps unchanged) — a non-string `path` cannot
  silently widen to the whole project, junk limits cannot
  silently default, `env` cannot silently not apply to a
  bash command. MCP agent arguments must be an object (keys
  stay the server schema's business); catalog `uri`/`name`
  are non-empty and `get_prompt` arguments a string map.
  `agent::tool_detail` pins bash command, git path,
  diagnostics path+language, `lsp` known operation + every
  file spelling, search pattern spellings, web URL/query,
  and MCP tool name (catalog uri/prompt name) — never a
  `description` label or the arguments JSON; the desktop
  modal appends MCP arguments display-only. Every built-in
  and MCP tool now has both properties (rounds 349–354).
- **Undo (core `snapshots`).** `write_file`/`edit_file` capture
  before-contents ahead of the mutation and commit after-contents
  only on success (no-op writes record nothing; oversized/non-UTF-8
  files skip with a note in the tool output). Stacks are per
  session, in-memory, capped (50 entries / 16 MiB / 1 MiB per file);
  a new edit clears redo. Undo/redo verify the file still matches
  the expected side and refuse on divergence (snapshot kept) unless
  forced, and refuse snapshots outside the session's current
  project root even when forced. `bash` mutations are not captured
  and undo does not survive an app restart; both limits are stated
  in the UI rather than implied away. `/undo [count|all|status]`
  (round 121) is UI sequencing over the same one-at-a-time
  commands — no bulk core operation, no bulk force.

Round 266: **Nested skill grouping directories** (rows 5/6/20 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official skills guide (page text, crawled 2026-12-18) — `SKILL.md` may be nested in grouping directories (`teams/release/SKILL.md` is the `release` skill), Markdown files must sit at the source root, a directory containing `SKILL.md` is one skill and is not searched for more, hidden files/directories and `node_modules` are skipped, and the search stops six directories below the source root. The one-level loader here silently missed every grouped skill. Now one recursive loader serves all sources — discovered (project `.boc`/`.opencode`/`.claude`/`.agents`, user + compat), round-265 configured directories, and plugin skills — walking sorted depth-first so same-name resolution stays deterministic and existing source precedence is unchanged; `base_dir`/resources come from the actual skill folder, symlinked grouping directories and skill files are never followed (named in the catalog errors), and a per-source cap of 2048 scanned directories stops a huge configured tree walk, named rather than silent. CLI help and the `boc skills` empty hint name the nested form; the DEMO configured skill now sits at `teams/team-review/SKILL.md`. Honest limits: HTTP skill catalogs are still **not fetched** (round 265), frontmatter `name` still wins over the folder name with a mismatch warning (OpenCode's path-ID/display-name split is not adopted; existing behaviour preserved), the lowercase `skill.md` fallback is retained, skill bodies remain guidance rather than permissions, and the shell is uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 265 exactly (Cargo 705: 700 unit + 5 E2E; UI 1489/1489; DEMO check-ui 3320 executed checks; parity 16/24/4). Tests: Cargo 710 (705 unit: 111 CLI + 594 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1493/1493, DEMO check-ui 3321 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/merged-config.png` (DEMO, regenerated and inspected; skills segment visible in the merged row). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

Round 265: **Configured `skills` directories** (rows 5/6/20 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official config + skills guides (page text, crawled 2026-12-18) — the `skills` key (v2 array of local directories / HTTP catalog URLs, v1 `{paths, urls}` object) was an unknown key here, so a shared team skills directory named in config silently never loaded. Now entries combine live across layers (global / `OPENCODE_CONFIG` / user, then project; 32 per layer, 64 total, re-read per turn/listing, never persisted) and explicit entries outrank discovered sources with a later entry/layer winning a same-name skill, as in OpenCode. Relative entries resolve against the project root; trusted/user layers may name `~/…` and absolute directories, while a project entry is confined to a relative directory inside the project (canonical check at load, so a symlinked directory cannot escape — a checkout must not pull arbitrary local instruction packs into a prompt). A configured directory that is missing or not a directory is named in the catalog errors, the same directory named twice loads once, and `{env:…}`/`{file:…}` references are never substituted. Surfaces: CLI chat turns and `boc skills` (arguments parse before anything is read), desktop turns and Settings → Project context (configured skills list with source `configured`), merged summary + Settings row, doctor (entries/layers count), `boc config show|get|validate` (known key, URL entries redacted), `boc import` carries either spelling raw, wholesale `config set|unset skills` refuses like other structured keys. Honest limits: HTTP skill catalogs are **not fetched** (warned by layer — no config-named network fetch or download cache runs here, a deliberate deviation from OpenCode), nested grouping directories (`teams/release/SKILL.md`) are not discovered (same one-level loader as discovered sources), skill bodies remain guidance rather than permissions, and the shell is uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 264 exactly (Cargo 700: 695 unit + 5 E2E; UI 1484/1484; DEMO check-ui 3314 executed checks; parity 16/24/4). Tests: Cargo 705 (700 unit: 111 CLI + 589 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1489/1489, DEMO check-ui 3320 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/merged-config.png` (DEMO, regenerated and inspected; skills segment visible in the merged row). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

Round 264: **Compaction `tail_turns`** (rows 5/6/25 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official compaction + V1-migration guides (page text, crawled 2026-12-18) — v1's `compaction.tail_turns` (maximum recent user turns kept verbatim beside the summary, following assistant/tool messages included) was warned as not applied here, so a migrated config's turn cap was silently dropped. OpenCode v2 dropped the field (warns and ignores it, as with `prune`); like `prune` (round 233) the v1 spelling is honoured here so migrated configs keep the retention they asked for. Now `tail_turns` (integer 0–10,000; wrong-typed/out-of-range warns by name, value never echoed) caps the kept tail at the start of the Nth-from-last user turn, on top of the `keep.tokens`/message-count tail — both caps apply, whichever keeps less, in the summary plan and in prune's protected tail; the cap alone can make older turns summarizable even when the count tail covers everything, `0` keeps no turn verbatim, a cap at/above the turn count is no cap, a prior compaction summary is not a user turn and never consumes the budget, and the orphan-tool extension still pulls an issuing assistant in. Merged field-for-field across the same trusted layers as round 233 (global / `OPENCODE_CONFIG` under user config, per-field source; project `compaction` still ignored + warned). Surfaces: merged summary + Settings row (`tail_turns 3 (from …)`), doctor, CLI turn note (threshold + keep tail + turn cap), config inspection/`config get` (shown as stored when usable, dropped with a warning otherwise); `boc import` already carried the object raw. Honest limits: `compaction.background` (summary written ahead of time, on by default in OpenCode v2) still warns as not applied — it would spend billed summary calls before compaction is due, so it is not adopted silently; manual `/compact` keeps its explicit recent-message count and does not consult `tail_turns`; shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 263 exactly (Cargo 699: 694 unit + 5 E2E; UI 1484/1484; DEMO check-ui 3313 executed checks; parity 16/24/4). Tests: Cargo 700 (695 unit: 111 CLI + 584 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1484/1484, DEMO check-ui 3314 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/compaction-config.png` (DEMO, regenerated and inspected; tail_turns segment visible in the merged row). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

Round 263: **Compaction `keep.tokens` + `buffer`** (rows 5/6/25 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official config + compaction guides (page text, crawled 2026-12-18) — the v2 compaction spellings were warned as not applied here, so a migrated config's recent-tail size and free-window share were silently dropped. Now `compaction.keep.tokens` (non-negative integer, capped 2,000,000; v1 `preserve_recent_tokens` is its alias, `keep.tokens` wins within a layer with a disagreement warning) keeps roughly that many estimated tokens of recent non-system conversation beside the summary instead of the fixed 12-message tail — in the summary plan and in prune's protected tail, still extended backwards so the tail never starts with an orphan tool result, `0` keeps none, and a tail covering everything summarizes nothing. `compaction.buffer` (percentage string `"1%"`–`"99%"`, decimals to two places stored exactly as basis points, or an integer token count) sets the window share kept free: `20%` of a 128k window compacts at ~102k (OpenCode's own example), a token buffer at/over the window is ignored for the default rule as OpenCode documents, and an unknown window applies either form to the 100k default base so the setting still bites. `buffer`/`reserved` merge as one setting in two spellings — a layer setting either replaces the other, `buffer` wins within a layer — across the same trusted layers as round 233 (global / `OPENCODE_CONFIG` under user config, field-for-field with per-field sources; project `compaction` still ignored + warned, a checkout does not decide when history is summarized). Surfaces: merged summary + Settings row (`buffer 12.5% (from …), keep.tokens 15000 (from …)`), doctor, CLI turn note (threshold + keep tail), config inspection/`config get` (both spellings shown as stored, precedence named, unknown sub-keys by name only, values of unknown keys never shown); `boc import` already carried the object raw. Honest limits: token counts are the existing ~4-chars/token estimate, not a tokenizer, so the kept tail is approximate; OpenCode's default buffer (15%, at least 16k) is deliberately not adopted — unset still means the pre-233 rule (80% of a known window, else 100k); `compaction.background` (summary written ahead of time) and v1 `tail_turns` still warn as not applied; manual `/compact` keeps its explicit recent-message count and does not consult `keep.tokens`; shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 262 exactly (Cargo 694: 689 unit + 5 E2E; UI 1484/1484; DEMO check-ui 3312 executed checks; parity 16/24/4). Tests: Cargo 699 (694 unit: 111 CLI + 583 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1484/1484, DEMO check-ui 3313 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/compaction-config.png` (DEMO, regenerated and inspected; buffer/keep.tokens segment visible in the merged row). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

Round 262: **MCP OAuth extra fields — `callback_port` / `redirect_uri` / `auth_server_metadata_url` / `client_secret`** (rows 5/6/10 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official MCP-servers docs (page text, crawled 2026-12-18) — the four v2 pre-registered-client fields were silently dropped here, so a confidential client, a fixed callback port/redirect, or a server with no protected-resource metadata could not sign in as configured. Now all four apply in desktop sign-in (catalog + installed/custom, one flow): `callback_port` (1–65535) binds that exact loopback port and a taken/privileged port fails by name with no silent ephemeral fallback; `redirect_uri` must be plain http on a loopback host (127.0.0.1/localhost/[::1]) with a non-root path and no credentials/query/fragment, its port and `callback_port` must agree, and a portless URI takes `callback_port` (inserted into the URI sent) or refuses; `auth_server_metadata_url` (https, http only on loopback, no credentials/query/fragment) is fetched directly instead of protected-resource discovery and validated like a discovered document (https endpoints, PKCE S256); `client_secret`/`clientSecret` is sent only in the token request body at sign-in/refresh. Secret handling: a configured secret is carried **in memory only** — `skip_serializing`, redacted in Debug, presence-only on every listing, never written to any file by this app; durable spellings are `client_secret_env` (our stored env-var name) or `client_secret: "{env:NAME}"` in the declaring layer (trusted layers substitute it in memory; a missing variable refuses by name instead of falling back to a public client), a literal secret in `config.json` warns in inspection and is dropped by any save (including sign-in's own registration save — use the env spelling), `boc import` carries the three non-secret fields plus an `{env:NAME}` secret as `client_secret_env` and never copies a literal, and a secret without a `client_id` refuses. Fields parse from trusted OpenCode layers (project MCP still never contributes), `mcp.json`, and user `config.json`, merge field-for-field (the secret pair moves as a unit), validate in `problem()`/inspection/desktop sign-in before anything is contacted, and list by port/presence only (`boc mcp installed|check` text+JSON notes, config inspection summary, merged summary + Settings row, desktop card notes). Honest limits: headless CLI still never signs in or refreshes (fields are listing/validation only there), no CIMD (a configured `redirect_uri` disabling it is moot — dynamic registration registers the configured redirect instead), no paste-the-callback-URL prompt for SSH/container sign-in, a metadata document's own issuer is trusted as-is (no cross-check against a previously saved issuer — the URL must come from trusted/user config), catalog entries get these fields only if the user's own config stub declares them, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 261 exactly (Cargo 685: 680 unit + 5 E2E; UI 1480/1480; DEMO check-ui 3308 executed checks; parity 16/24/4; one flaky local-server web test failed once and passed on rerun). Tests: Cargo 694 (689 unit: 111 CLI + 578 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1484/1484, DEMO check-ui 3312 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/mcp-installed.png` (DEMO, regenerated and inspected; OAuth sign-in field notes visible on the acme-docs card). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

Round 261: **OpenCode v2 MCP server fields — `disabled` / `oauth: false` / `cwd` / `protocol` / `codemode` / `pool`** (rows 5/6/10 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official MCP-servers docs (page text, crawled 2026-12-18) — several v2 per-server fields were silently wrong here: `disabled: true` (the v2 do-not-connect switch) was ignored, so a server disabled in OpenCode connected here; `oauth: false` (header/API-key servers) was a load problem in trusted/mcp.json layers, marked the entry OAuth, and failed the whole user `config.json` load; local `cwd` and `environment` were dropped on import/config; `protocol`/`codemode`/`pool` vanished. Now `disabled` applies everywhere (either disable spelling sticks, wrong-typed disables + load problem, desktop catalog Connect refuses a configured disable/problem before installing/spawning/contacting), `oauth: false` means header/API-key credential with no browser sign-in and no stored-token read (twin-file stick, overlay precedence, explicit `auth: oauth` + `oauth: false` in one entry is a named contradiction), local `cwd` resolves relative to the workspace / `~/` from home / absolute as written at CLI + desktop installed/catalog spawns (missing directory refuses by name before spawning; trusted-layer `{env:…}` substitution; remote `cwd` noted as ignored), and `environment`/`env` + command-array load in user config (manual serde, round-trips `oauth: false`/`disabled: true`). `protocol: legacy` is exactly what this client speaks, `protocol: auto` gets the legacy fallback with a named note (no `server/discover` probe), and a required `protocol: 2026-07-28` refuses by name instead of silently downgrading; `codemode: false`/`pool: false` are this app's behaviour, explicit `codemode: true`/`pool: true` are named as not applied in `InstalledMcpServer::notes()` on every listing (`boc mcp installed|check` text+JSON, config inspection summary, merged summary + Settings row, desktop card notes + `OAuth off · header/API key` label) instead of silently ignored. `boc import` carries all of them (usable shapes only). Safety: project config still cannot add MCP servers at all, values never echoed beyond the user's own cwd/command on CLI listings (desktop DTO carries presence + notes only), env/header values names/counts only. Honest limits: no Code Mode `execute` tool, no cross-directory connection pooling, no 2026-07-28 revision/probe, OpenCode's defaults (`codemode: true`, remote `pool: true`, `protocol: auto`) are stated in docs rather than noted on every server that never wrote them, extra OAuth fields (`callback_port`/`redirect_uri`/`auth_server_metadata_url`/`client_secret`) still not applied, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 260 exactly (Cargo 682: 677 unit + 5 E2E; UI 1476/1476; DEMO check-ui 3303 executed checks; parity 16/24/4). Tests: Cargo 685 (680 unit: 111 CLI + 569 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1480/1480, DEMO check-ui 3308 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/mcp-installed.png` (DEMO, regenerated and inspected; disabled/oauth-off card + codemode/pool notes visible). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

Round 260: **Global MCP timeouts** (rows 5/6/10 improve; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's global MCP timeout defaults were ignored here — only a per-server scalar `timeout` (round 227) bounded requests, a per-server `timeout` object was a load problem in trusted layers and failed the whole user config load through the scalar alias, and `mcp.timeout` in a v1-shaped file parsed as a server named "timeout". Now the v2 `mcp.timeout` object (`startup`/`catalog`/`execution`, ms) and the v1 `experimental.mcp_timeout` integer (catalog + execution, OpenCode's migration; native object wins per field within a layer), plus our user-config top-level `mcp_timeout`, merge live field-for-field from trusted layers (global / `OPENCODE_CONFIG`) under user config, re-read per listing/turn, never persisted (`crates/core/src/mcp.rs` `McpTimeoutSettings`/`parse_mcp_timeouts_root`, `merged_config.rs`); a project value is ignored with a warning (a checkout must not stall or starve the user's MCP servers; project MCP servers were already ignored). Precedence per purpose: explicit CLI `--timeout` (uniform) > scalar per-server `timeout` (wins every purpose) > per-server `timeout` object field > global default > caller default (120s CLI, shell default desktop). The transport picks the purpose from the JSON-RPC method (`initialize` → startup; `tools/list`/`resources/list`/`resources/templates/list`/`prompts/list`/`completion/complete` → catalog; tool calls, prompt retrieval, resource reads, subscribe → execution; HTTP idle-stream header wait stays `min(startup, 5s)`), in CLI chat/check/complete/subscribe/prompt/resource paths and desktop catalog/installed/OAuth connects (the installed entry carries the stamped global defaults). Surfaces: Settings → Project context merged row, `boc chat --dry-run`, `boc mcp installed|check` (text + JSON `timeouts`), doctor, `boc config get|show|validate mcp_timeout` (usable fields only), `boc import` carries `mcp.timeout` + per-server objects (usable fields only); wholesale set/unset refuses (structured key). Safety: bounds stay 100–600000ms per purpose (OpenCode's 12-hour execution default is deliberately not honoured — a hung server must not stall a turn past ten minutes; out-of-range warns/refuses by field name, values never echoed beyond counts), bad per-server object fields list as a problem and never connect half-configured, `mcp.timeout` is no longer a phantom server (unless it carries type/command/url). Honest limits: no OpenCode 2-second startup wait/skip or cached-tools background connect (connect still waits for initialize + catalog within the startup/catalog timeouts), no `pool`/`protocol`/`codemode` MCP keys, catalog servers get global defaults only through their installed entry (Connect installs first), shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 259 exactly (Cargo 679: 674 unit + 5 E2E; UI 1471/1471; DEMO check-ui 3299 executed checks; parity 16/24/4). Tests: Cargo 682 (677 unit: 111 CLI + 566 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1476/1476, DEMO check-ui 3303 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/merged-config.png` (DEMO, regenerated and inspected; timeout prose visible, values asserted in scene DOM). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

Round 259: **MCP watched-update OS notification** (row 11 improves; counts unchanged **16 present / 24 partial / 4 missing**): round 258 made notification polling background, but a watched-resource update while the window was away only toasted in-app — no OS notification, stated everywhere. Now a **separate opt-in** (`boc.notifyMcpUpdates`, off by default; consent to turn-complete alerts is not consent to server-driven ones) posts one fixed generic OS notification when a subscribed resource updates while the window is hidden or unfocused (`ui/app.js` `maybeNotifyMcpUpdate`/`mcpUpdateNotificationDue`/`setNotifyMcpUpdates`/`mcpNotifyStatusText`): Settings → Desktop checkbox + status line, `/notify mcp [status|on|off]` in the composer (explicit, never a toggle, works mid-turn; `/notify mcp test`/extra words refuse unrepeated), and palette toggle/status. Safety: only the kind (`"mcp-update"`) crosses the bridge — the server name and resource URI are server-supplied and never leave the app; the shell owns the fixed wording ("Watched resource updated" / "An MCP resource you are watching changed.", `notification_copy` in `src-tauri/src/main.rs`, whose unknown-kind error no longer echoes its input); a whole poll batch coalesces to one notification and the gate enforces at most one per 30 seconds, so a spammy server cannot flood the OS; `list_changed` catalog refreshes do not notify; failures warn once; DEMO simulates and persists nothing; notifications are still shown to the user only — never injected into a session. Honest limits: off unless opted in, nothing fires while the window is focused (the in-app toast is the signal then), polling still starts only once a server is connected in the desktop (no auto-connect on app start), an `http-reply-only` server still only queues notifications on a reply, no push into a session, and the shell is uncompiled on this VM (webkit2gtk/gtk), DEMO/UI-tested. Baseline verified first and matched round 258 exactly (Cargo 679: 674 unit + 5 E2E; UI 1465/1465; DEMO check-ui 3296 executed checks; parity 16/24/4). Tests: Cargo 679 (674 unit: 111 CLI + 563 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1471/1471, DEMO check-ui 3299 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/mcp-subscribe.png` (DEMO, regenerated and inspected). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

Round 258: **MCP background notification polling** (row 11 improves; counts unchanged **16 present / 24 partial / 4 missing**): round 257 made a `list_changed` notification auto-refresh its catalog, but desktop polling still stopped when the catalog modal closed — a watched-resource update or a `list_changed` arriving while the user was back in the chat waited queued for the next open, stated everywhere. Now, while any MCP server stays connected, the UI keeps draining the notification queue in the background (`ui/app.js` `ensureMcpNotificationPolling`/`mcpNotificationPollDue`): 2s cadence with the catalog open, 10s with it closed, an in-flight poll is never overlapped, and polling stops at the last disconnect. A watched update toasts as before; a refreshed/failed auto-refresh toasts when the modal is closed and lands on the card either way; a background refresh updates the catalog state the slash/`@` menus read without rendering a hidden modal, and refreshed tools apply from the next turn (every call still permission-gated). The shell is unchanged apart from its doc comment: the same zero-wait drain, an `mcp.use` policy deny still refuses the poll before any request, notification params are never forwarded, notifications are shown to the user only — never injected into a session — and only a `list_changed` triggers list calls (coalesced and capability-gated as in round 257; nothing is called, read or executed). Honest limits: polling starts once the catalog has been listed with a connected server (connect/subscribe/OAuth completion all list it; there is still no auto-connect on app start, so nothing polls before the first connect), there is no OS notification and no push into a session (in-app toast + card lines only), an `http-reply-only` server still only queues notifications on a reply — background polling cannot invent delivery the transport does not have — and the shell is uncompiled on this VM (webkit2gtk/gtk), DEMO/UI-tested. Baseline verified first and matched round 257 exactly (Cargo 679: 674 unit + 5 E2E; UI 1462/1462; DEMO check-ui 3294 executed checks; parity 16/24/4). Tests: Cargo 679 (674 unit: 111 CLI + 563 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1465/1465, DEMO check-ui 3296 executed checks, clippy/fmt clean (shell rustfmt-checked). Screenshot `docs/screenshots/mcp-subscribe.png` (DEMO, regenerated). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

Round 257: **MCP `listChanged` auto-refresh** (row 11 improves; counts unchanged **16 present / 24 partial / 4 missing**): rounds 251–256 delivered server notifications (stdio idle, HTTP idle stream, bounded reconnect) but a `notifications/{tools,resources,prompts}/list_changed` note only landed on the card — the connect-time tools/prompts/resources snapshots stayed stale until a manual reconnect, stated everywhere. Now the named catalog re-lists itself (`crates/core/src/mcp_client.rs` `McpListChangedPlan`/`refresh_catalogs`/`refresh_for_notifications`/`apply_catalog_refresh`): exact-method classification, duplicates in one drained batch coalesce to one re-list per catalog (a spammy server costs at most one list per catalog per batch, bounded by the caller's poll cadence), resources/prompts only refresh when that capability was advertised, and only list calls run (`tools/list`, `resources/list` + templates, `prompts/list` — nothing is called, read or executed). A failed re-list keeps the old snapshot and reports a label only, never server error text. Desktop: polling widened from subscribed-only to every connected server while the catalog modal is open, the shell fetches without its connection lock and applies under it only if that exact connection is still live (a disconnect/reconnect mid-fetch inherits nothing), refreshed tools register on the next turn (an in-flight turn keeps its registry; every refreshed tool still passes the permission gate and an `mcp.use` policy deny still refuses the poll before any request), prompts join the slash menu and resources/templates the `@` menu and subscribe buttons, and the card states the auto-refresh plus its boundary with refreshed/failed lines. CLI: `boc mcp subscribe` refreshes during the watch and reports `refreshed_catalogs`/`refresh_failed_catalogs` in JSON (text lines too; the one-shot watch proves/reports the refresh rather than feeding a later turn — CLI chat already connects fresh per invocation). Honest limits: polling still only while the desktop catalog modal is open (a `list_changed` arriving while it is closed waits queued for the next open; no background push into a session or OS notification), shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 256 exactly (Cargo 676: 671 unit + 5 E2E; UI 1459/1459; DEMO check-ui 3292 executed checks; parity 16/24/4). Tests: Cargo 679 (674 unit: 111 CLI + 563 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1462/1462, DEMO check-ui 3294 executed checks, clippy/fmt clean (shell rustfmt-checked). Screenshot `docs/screenshots/mcp-subscribe.png` (DEMO, regenerated). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

Round 256: **MCP idle-stream reconnect / `Last-Event-ID` resumability** (row 11 improves; counts unchanged **16 present / 24 partial / 4 missing**): round 254 opened the streamable-HTTP idle GET stream, but a server that later closed it (restart, proxy timeout, its own idle policy) left the connection reply-piggyback-only until a manual reconnect, stated everywhere. Now an accepted stream that ends is reopened automatically and boundedly (`crates/core/src/mcp_client.rs` `run_idle_stream`/`sse_event_meta`/`idle_reconnect_delay`): the last SSE `id:` is carried back as `Last-Event-ID` (only a header-safe token is kept — 1–256 visible ASCII, no spaces/control; an unsafe id is ignored, never echoed, an empty `id:` clears it; replay/resumability is the server's to honour, we never claim it), the server's `retry:` hint is clamped (100ms–60s) and used as a floor on a 1s-doubling backoff capped at 30s, and 5 consecutive failures (a refused/errored reconnect GET, or an accepted stream ending without queueing a notification) end it honestly reply-only — a queued notification resets the count, so a healthy watch whose server periodically closes the stream keeps resuming. The reconnect GET carries the same session id (shared, so a POST-rotated session is picked up), negotiated protocol version, configured headers and bearer token as POSTs, header wait still `min(timeout, 5s)`. Honest limits: a server that refuses the first GET (405 and friends) is never retried, shutdown/drop never reconnects, an overflowing >1 MiB event ends the stream without reconnect, while reconnecting the delivery label drops to `http-reply-only` (polling still waits up to its timeout, delivery may resume — no push is claimed in between), polling still only while the desktop catalog modal is open, no `listChanged` auto-refresh, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Copy updated where the label is stated: `boc mcp subscribe` text + JSON note, `boc mcp check` notifications line, desktop card delivery sentence, DEMO `?scene=mcp-subscribe` message. Baseline verified first and matched round 255 exactly (Cargo 673: 668 unit + 5 E2E; UI 1457/1457; DEMO check-ui 3290 executed checks; parity 16/24/4). Tests: Cargo 676 (671 unit: 111 CLI + 560 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1459/1459, DEMO check-ui 3292 executed checks, clippy/fmt clean (shell rustfmt-checked). Screenshot `docs/screenshots/mcp-subscribe.png` (DEMO, regenerated). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

Round 255: **Desktop custom MCP OAuth sign-in** (row 10 improves; counts unchanged **16 present / 24 partial / 4 missing**): round 253 gave installed non-catalog servers desktop cards, but a custom OAuth server could only reuse a stored unexpired token — browser sign-in was catalog-entry based, so a server added with `boc mcp add --oauth`, imported, or named in a trusted OpenCode layer could never be signed into in the app (and the CLI's "sign in in the app" advice was false for it). Now its card offers **Sign in & connect** and runs the same flow as a catalog entry (shell `McpOAuthTarget` — one flow, catalog or installed): stored token reused, expired token refreshed, otherwise protected-resource/authorization-server discovery + dynamic registration or the entry's declared pre-registered client, PKCE with loopback redirect, tokens in the OS keyring, then connect with the configured headers/timeout into the same live map (tools/prompts/resources/subscriptions in desktop turns), completion via `mcp://oauth-complete`, `pending_oauth` shown on the card while the browser step is in flight, and Disconnect now also signs out (tokens deleted; entry and registration identifiers kept, so re-sign-in needs no re-registration). Core contract (`crates/core/src/mcp.rs` `desktop_oauth_resource`/`effective_oauth_registration`): declared registration identifiers (`oauth: {client_id/clientId, scope(s), resource, issuer}`) are carried from the entry/trusted layer identifiers-only (`{env:…}` substituted in trusted layers; a `clientSecret`/token field is dropped at parse, never carried or shown), the registration this app saved in its own config wins field-for-field, a configured Bearer header still wins over sign-in (presence-only `has_bearer` on the card summary, so that card is not labelled not-signed-in), and OAuth on a non-remote transport, an unsafe server URL or declared resource, or an unusable declared client_id/scopes refuse before anything is contacted, without echoing the value — after the round-253 policy/disabled/problem validation, with the id still resolving only against the installed set (project config can never contribute one). Honest limits: no auto-connect on app start (Connect on the card is the act), headless CLI still never signs in or refreshes (it reuses the token the app stored), registration state for a server defined outside `config.json` is recorded as the usual identifiers-only stub there, no idle-stream reconnect/`Last-Event-ID` resumability yet, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 254 exactly (Cargo 670: 665 unit + 5 E2E; UI 1456/1456; DEMO check-ui 3286 executed checks; parity 16/24/4). Tests: Cargo 673 (668 unit: 111 CLI + 557 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1457/1457, DEMO check-ui 3290 executed checks, clippy/fmt clean (shell rustfmt-checked). Screenshot `docs/screenshots/mcp-installed.png` (DEMO, regenerated). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

Round 254: **HTTP MCP idle GET stream** (row 11 improves; counts unchanged **16 present / 24 partial / 4 missing**): rounds 251–253 made resource subscriptions watchable in CLI + desktop, but streamable HTTP only queued notifications piggybacking on a reply — between requests a remote server could not deliver an update, and every surface said so. Now connect opens the spec's optional idle GET stream after `initialize` + `notifications/initialized` (`crates/core/src/mcp_client.rs` `start_idle_notifications`/`open_idle_stream`): GET on the same endpoint with `Accept: text/event-stream` only, carrying the same session id, negotiated protocol version, configured headers and bearer credential as POSTs, header wait bounded by `min(configured timeout, 5s)` so a hanging GET cannot stall connect. A server that accepts (2xx + SSE) gets a reader task queuing cleaned/capped notifications incrementally (blank-line event framing across chunks, 1 MiB partial-event cap, server-initiated requests never queued or answered, queue cap shared with the reply path); `poll_notifications` waits on it up to its timeout. A server that refuses (405 and friends, non-SSE reply, error, header hang) or later closes the stream leaves the connection honestly reply-piggyback-only — opening the stream never fails a connect, shutdown/drop aborts the reader and ends the claim, and there is no auto-reconnect or `Last-Event-ID` resumability yet (a closed stream stays closed until reconnect, stated). Delivery is now a three-state label everywhere (`stdio-idle` / `http-idle-stream` / `http-reply-only`, core `notification_delivery_label`): `boc mcp subscribe` text + JSON, `boc mcp check` gains a `notifications:` line and `notification_delivery` JSON field (null when not probed), the desktop catalog DTO/subscribe/poll results carry the live label from the connection, and the card sentence names the open idle stream or the refusal plainly. Honest limits: polling still only while the desktop catalog modal is open (no background push into a session, no OS notification), no `listChanged` auto-refresh, desktop browser OAuth sign-in still catalog-entry based, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 253 exactly (Cargo 668: 663 unit + 5 E2E; UI 1453/1453; DEMO check-ui 3285 executed checks; parity 16/24/4). Tests: Cargo 670 (665 unit: 111 CLI + 554 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1456/1456, DEMO check-ui 3286 executed checks, clippy/fmt clean (shell rustfmt-checked). Screenshot `docs/screenshots/mcp-subscribe.png` (DEMO, regenerated). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

Round 253: **Desktop live MCP for installed servers** (row 10 improves; counts unchanged **16 present / 24 partial / 4 missing**): the desktop could only connect MCP servers from the built-in catalog, so a server added with `boc mcp add`, imported, or named in a trusted OpenCode layer auto-connected in CLI chat but was unreachable in the desktop — no tools, prompts, resources or subscriptions there. Now installed non-catalog servers are cards beside the catalog in the MCP modal (source badge, e.g. `installed · global (opencode)`) and Connect/Disconnect work for them through the same live map every turn/prompt/resource/subscribe path already reads, so their tools register permission-gated in desktop turns. Core contract (`crates/core/src/mcp.rs` `DesktopInstalledMcp`/`desktop_installed_cards`/`validate_desktop_installed_connect`): the summary crossing to the UI carries id/transport/source/enabled/problem/header names/timeout only — URL, command, args, env and header values never leave core; validation refuses an `mcp.use` policy deny, a disabled entry (the standing do-not-connect switch a Connect click must not override — `boc mcp enable <id>` is the switch, and the card offers no Connect), and structural problems (unsafe URL, missing command, legacy SSE, reserved header) before anything spawns or is contacted, and already-connected reports instead of respawning. Shell (`list_mcp_catalog` appends the cards, `connect_installed_mcp_desktop`, disconnect branch): the id must resolve against the installed set (user files + trusted layers; project config can never contribute one, policy-denied already removed by core), stdio spawns with its env in the project root, remote sends configured headers plus a configured Bearer <redacted> or a stored unexpired OAuth token, the configured timeout bounds requests, and disconnect is live-only (entry and stored sign-in kept). Honest limits: desktop browser OAuth sign-in is still catalog-entry based (a custom OAuth server reuses a stored token only and the refusal says so), no auto-connect on app start (Connect on the card is the act, unlike CLI chat), an unreadable installed set adds no cards (Settings' merged summary warns), no HTTP idle stream, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 252 exactly (Cargo 665: 660 unit + 5 E2E; UI 1449/1449; DEMO check-ui 3274 executed checks; parity 16/24/4). Tests: Cargo 668 (663 unit: 111 CLI + 552 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1453/1453, DEMO check-ui 3285 executed checks, clippy/fmt clean (shell rustfmt-checked). Screenshot `docs/screenshots/mcp-installed.png` (DEMO). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

Round 252: **Desktop MCP subscribe UI** (row 11 improves; counts unchanged **16 present / 24 partial / 4 missing**): round 251 made resource subscriptions watchable from the CLI, but the desktop card only named the capability and the CLI verb — a connected server's listed resources could not be watched where the user already was. Now the connected card offers Subscribe/Unsubscribe per listed resource (first 8 shown, the rest named as CLI-watchable) with a watching badge, and polls queued notifications every 2s while the catalog modal is open with an active subscription: a watched `notifications/resources/updated` toasts and lands on the card, `list_changed`/other notes land on the card only (no auto-refresh yet), last 5 lines kept in memory. Core contract (`crates/core/src/mcp.rs` `McpNotificationKind`/`kind`/`is_for_subscription`/`notification_delivery_label`/`validate_desktop_subscription`): classification by exact method, a watched update only when the cleaned URI exactly matches a subscribed one, delivery labelled `stdio-idle` vs `http-reply-only` (streamable HTTP here still has no idle GET stream — piggyback only, stated on the card), and desktop subscribe is snapshot-bound — listed resources only, capability required, an unlisted URI refused without echoing or probing it (a typed URI stays `boc mcp subscribe`). Shell (`mcp_subscribe_resource`/`mcp_unsubscribe_resource`/`mcp_poll_notifications`, catalog DTO gains listed/subscribed URIs + delivery label): connected-in-desktop only, an `mcp.use` policy deny refuses subscribe/poll before any request (unsubscribe stays allowed as cleanup), notification params are never forwarded to the UI (method/uri/kind/watched only), subscribing reads nothing and notifications are shown to the user only — never injected into a session or model turn. Honest limits: polling only while the catalog modal is open (no background push into a session, no OS notification), no HTTP idle stream, no `listChanged` auto-refresh, snapshot resources need a reconnect to refresh, desktop live MCP still needs a catalog connect, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 251 exactly (Cargo 663: 658 unit + 5 E2E; UI 1447/1447; DEMO check-ui 3271 executed checks; parity 16/24/4). Tests: Cargo 665 (660 unit: 111 CLI + 549 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1449/1449, DEMO check-ui 3274 executed checks, clippy/fmt clean (shell rustfmt-checked). Screenshot `docs/screenshots/mcp-subscribe.png` (DEMO). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

Round 251: **MCP resource subscriptions** (row 11 improves; counts unchanged **16 present / 24 partial / 4 missing**): rounds 247–250 made MCP prompts invocable, resources/templates attachable and arguments completable, but a resource that changes server-side could not be watched — subscriptions were stated missing because neither transport delivered server notifications to a listener. Now they do, honestly per transport (`crates/core/src/mcp.rs` `McpNotification`/`parse_mcp_notification`/`McpStdioClient::poll_notifications`, `crates/core/src/mcp_client.rs` `subscribe_resource`/`unsubscribe_resource`/`poll_notifications`/`can_deliver_idle_notifications`): a server advertising `resources.subscribe` accepts `resources/subscribe`/`resources/unsubscribe` (capability-gated, refused by name without a request otherwise; deduped per connection, capped at 64, URI validated like `resources/read` and never echoed in errors), and `notifications/resources/updated` are cleaned/capped before any caller sees them (method one word ≤128 chars, usable `uri` extracted, oversized params truncated, queue capped at 256 dropping oldest; responses and server-initiated requests are never mistaken for notifications). Delivery is real where the transport allows it and stated where it does not: the stdio pipe delivers while idle (the reader thread always forwards lines, and notifications arriving mid-request are queued instead of discarded), while streamable HTTP here has no idle stream — notifications piggybacking on a reply's SSE/batch body are queued, nothing arrives between requests, and `can_deliver_idle_notifications`/`delivery` say which shape a connection has instead of faking a push channel. CLI: `boc mcp subscribe [--json] [--timeout <secs>] [--watch <secs>] <id> <uri>` against an installed+enabled server (user files + trusted OpenCode layers only, project config can never add one; an `mcp.use` policy deny and a disabled server refuse before spawning; watch default 30s, 0 = subscribe/unsubscribe only, max 3600; text prints method + uri as notifications arrive, JSON collects them with the delivery shape; unsubscribe + shutdown after; strict parse, help/completions know it), and `boc mcp check` reports `supports_resource_subscriptions` in text + JSON. Desktop: the catalog card names the advertised capability and the CLI watch verb, stating plainly that the desktop has no subscribe button yet (`supports_resource_subscriptions` on the shell DTO, DEMO `?scene=mcp-subscribe`). Safety: notifications are server-supplied untrusted data for the user to see, never a model tool or an injected message, and subscribing reads nothing. Honest limits: no desktop subscribe button or background push into a session yet, no HTTP idle GET stream (reply-piggyback only, stated in output), `listChanged` notifications are collected by the same queue but nothing auto-refreshes catalogs on them, URIs without `://` stay catalog-tool-only for attach, desktop live MCP still needs a catalog connect, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 250 exactly (Cargo 658: 653 unit + 5 E2E; UI 1443/1443; DEMO check-ui 3260 executed checks; parity 16/24/4), after clearing stale own `boc-*` Chrome profiles that had filled `/tmp` (512M, 100%) and made a repeat check-ui run fail empty — the first run had passed all 3260. Tests: Cargo 663 (658 unit: 111 CLI + 547 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1447/1447, DEMO check-ui 3271 executed checks, clippy/fmt clean (shell rustfmt-checked). Screenshot `docs/screenshots/mcp-subscribe.png` (DEMO). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

Round 250: **MCP argument completion** (row 11 improves; counts unchanged **16 present / 24 partial / 4 missing**): rounds 247–249 made MCP prompts invocable as slash commands and resource templates attachable by typing, but the argument values themselves were typed blind — a server that knows the valid paths/ids/focus values could not suggest them. Now `completion/complete` works end-to-end (`crates/core/src/mcp_client.rs` `McpCompletionRef`/`McpCompletion`/`parse_completion_result`/`McpClient::complete`): a server advertising the `completions` capability suggests values for a prompt argument (`ref/prompt`) or a resource-template variable (`ref/resource`), with already-resolved arguments sent as `context.arguments` so later suggestions can depend on earlier ones; a server without the capability is refused by name without a request, inputs are validated/capped (argument one word, partial/context values ≤1000 chars, ≤32 context pairs, no duplicate/self context) and never echoed in errors, and results are cleaned before any UI sees them (strings only, ≤100 values, ≤512 chars each, control characters and duplicates dropped — a suggestion is inserted into a composer, so a newline in one must never forge a second line). CLI: `boc mcp complete [--json] [--timeout <secs>] <id> (--prompt <name> | --resource <uri>) --arg <name> [--value <partial>] [--context <name=value>]...` against an installed+enabled server (user files + trusted OpenCode layers only, project config can never add one; an `mcp.use` policy deny and a disabled server refuse before spawning; connection shut down after; strict parse, help/completions know it), and `boc mcp check` reports `supports_completions` in text + JSON. Desktop: typing an MCP prompt argument (`/filesystem:summarize src/main.rs per`, positional or `name=value`, previous arguments as context) or a simple trailing-`{var}` template variable (`@filesystem:memo://par`) asks the connected server (debounced 250ms, sequence-guarded, snapshot-bound reference — the shell never probes an arbitrary prompt/template, policy deny refuses) and shows suggestions in the existing mention menu as `MCP completion` rows; picking one only fills the composer (a prompt value with spaces is quoted to stay one argument, a resource value must stay inside its URI segment), the catalog card names the capability, and `list_custom_commands` carries `mcp_completion_servers` + each prompt's declared argument names. Safety: suggestions are server-supplied untrusted text, never a model tool, and picking one runs/reads/sends nothing. Honest limits: no subscriptions (neither transport delivers server notifications to a listener, so subscribing without one would be a fake — stated in code), desktop prompt completion is first-line positional/`name=value` and not inside quotes, desktop resource completion covers a simple trailing `{var}` template only (CLI takes any reference the user types), URIs without `://` stay catalog-tool-only, desktop live MCP still needs a catalog connect, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 249 exactly (Cargo 654: 649 unit + 5 E2E; UI 1439/1439; DEMO check-ui 3248 executed checks; parity 16/24/4). Tests: Cargo 658 (653 unit: 110 CLI + 543 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1443/1443, DEMO check-ui 3260 executed checks, clippy/fmt clean (shell rustfmt-checked). Screenshot `docs/screenshots/mcp-completion.png` (DEMO). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

Round 249: **MCP resource-template expansion** (row 11 improves; counts unchanged **16 present / 24 partial / 4 missing**): round 248 attached only URIs listed verbatim in `resources/list`, so a server exposing its resources through templates (`memo://{id}`) could not be attached by typing the expanded URI at all. Now `@<server>:<uri>` also attaches when the typed URI expands a template from the server's live `resources/templates/list`, in CLI chat and the desktop composer (`crates/core/src/mcp_client.rs` `uri_matches_resource_template`/`matching_resource_template`/`resource_template_variables`): an RFC 6570 matcher where literals must match exactly, every variable value is non-empty and confined to its operator's character class (a simple `{id}` cannot smuggle a `/`, `?` or `#` past the declared segment; `{+path}` reserved expansion is the server opting into paths; `{.ext}`/`{/seg}`/`{;v}`/`{?format,limit}`/`{#section}` match only their expansion shape with declared names in order; explode and `:n` prefix modifiers understood; a repeated variable must take the same value), consulted only when the URI is not listed verbatim, with the outcome chip and CLI report naming the template it came via (`via: "template"`). Desktop lists connected servers' templates in the `@` menu as `@<server>:<uriTemplate>` with an MCP-resource-template kind label and its fill-in variables (snapshot from connect time via `list_custom_commands`, refreshed on menu open; attach re-lists live, reconnect refreshes the menu), and picking one inserts the template with its first `{…}` placeholder selected so typing fills in the value. Safety: an arbitrary typed URI still refuses with attachable resources and templates named, never probed; an unexpanded `{placeholder}` token sent as-is refuses by name instead of degrading to a file mention; a templates-listing failure still attaches listed resources and is named in the refusal, server error text never echoed; all round-248 posture unchanged (installed+enabled / desktop connected-first, `mcp.use` policy, `--no-mcp`, `--dry-run` contacts nothing, plan mode may fetch, caps, provenance header, stored as typed). Honest limits: conservative RFC 6570 subset stated in code (variable names `[A-Za-z0-9_]+`, at most 8 expressions/32 variables, no explode inside `;`/`?`/`&`, no multi-variable reserved expressions, empty/undefined-variable expansions do not attach, percent-encoded variable names refused — an unparseable template never authorizes a read), URIs without `://` stay catalog-tool-only, no subscriptions/completion yet, desktop live MCP still needs a catalog connect, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 248 exactly (Cargo 651: 646 unit + 5 E2E; UI 1435/1435; DEMO check-ui 3240 executed checks; parity 16/24/4). Tests: Cargo 654 (649 unit: 109 CLI + 540 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1439/1439, DEMO check-ui 3248 executed checks, clippy/fmt clean (shell rustfmt-checked). Screenshot `docs/screenshots/mcp-resource-template.png` (DEMO). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

Round 248: MCP resources were only reachable as a model-called catalog tool here — OpenCode lets the user attach one directly by typing `@<server>:<uri>` in the composer, and typing one here just degraded to a missing `@<server>` file mention. Now `@<server>:<scheme>://…` attaches in CLI chat and the desktop composer (`crates/core/src/mentions.rs` `parse_resource_mentions`, `crates/core/src/mcp_client.rs` `render_resource_attach`): the named server must be installed + enabled (CLI: user files + trusted OpenCode layers only, project config can never add one; desktop: connected in Settings first, installed-but-not-connected refuses naming that step), an `mcp.use` policy deny refuses, and the URI must be in the server's live `resources/list` — an arbitrary typed URI is refused with the attachable tokens named, never probed, so template-expanded URIs are not attachable yet. The fetched `resources/read` content joins that turn (and any `@agent` child prompt) as attached context under a provenance header stating it is server-supplied untrusted data; binary blobs are placeholders, caps are 8 mentions / 32k chars each / 128k total / 64 content items with truncation named, empty contents refuse, the stored message stays exactly as typed, and edit/regenerate re-fetch. Desktop lists connected servers' resources in the `@` menu as `@<server>:<uri>` with an MCP-resource kind label (snapshot from connect time via `list_custom_commands`, refreshed on menu open; attach re-lists live, reconnect refreshes the menu), and outcome chips report each attach. Safety: the user typed the mention, so no permission prompt — but `--no-mcp` refuses by name, `--dry-run` reports `would_fetch_not_contacted` in `mcp_resources` and contacts nothing, plan mode may fetch while MCP tools stay excluded, server error text is scrubbed, one CLI connection per server shuts down after the fetch, and a quoted `@"server:uri"` still attaches a same-named project file. Honest limits: URIs without `://` (e.g. `urn:…`) and resource-template expansion stay catalog-tool-only, no subscriptions/completion yet, desktop live MCP still needs a catalog connect, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 247 exactly (Cargo 648: 643 unit + 5 E2E; UI 1431/1431; DEMO check-ui 3230 executed checks; parity 16/24/4). Tests: Cargo 651 (646 unit: 109 CLI + 537 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1435/1435, DEMO check-ui 3240 executed checks, clippy/fmt clean (shell rustfmt-checked). Screenshot `docs/screenshots/mcp-resource-attach.png` (DEMO). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

Round 247: MCP prompts were only reachable as a model-called catalog tool here — OpenCode turns each server prompt into a slash command (`/<server>:<prompt>`, arguments filling in declared order), and typing one here just failed as an unknown command. Now `/<server>:<prompt> args…` runs in CLI chat, `boc commands expand` and the desktop composer (`crates/core/src/mcp_client.rs` `McpPromptCommand`/`map_prompt_arguments`/`render_prompt_invocation`): a custom command of the same name wins (checked first, offline); otherwise the named server must be installed + enabled (CLI: user files + trusted OpenCode layers only, project config can never add one; desktop: connected in Settings first, installed-but-not-connected refuses naming that step), arguments map positionally in declared order (quote-aware) or by `name=value`, missing-required/extra/duplicate refusals name the argument only, never a value, and an unknown prompt lists the available slash names. The fetched `prompts/get` text becomes that turn's prompt under a provenance header (server role labels shown as labels — a claimed `system` message does not become one; binary/image placeholders, 64-message/128k-char caps named, empty refuses), the stored message stays exactly as typed, and edit/regenerate re-fetch. Desktop lists connected servers' prompts in the slash menu/palette/Settings with `<required> [optional]` hints (snapshot from connect time; invocation re-lists live, reconnect refreshes the menu). Safety: the user typed the invocation, so no permission prompt — but `--no-mcp` refuses by name, `--dry-run` reports `would_fetch_not_contacted` and contacts nothing, plan mode may fetch while MCP tools stay excluded, server error text is scrubbed, and the CLI fetch connection shuts down after (a build turn reconnects for tools normally). Honest limits: prompts whose server/prompt names cannot be typed as a slash command stay catalog-tool-only, no `@` resource attach, subscriptions, completion or template-expansion UI yet, desktop live MCP still needs a catalog connect, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first with two discrepancies found and fixed: Cargo matched the claimed 645 only after fixing a flaky round-246 child-session ordering test (same-millisecond children tie-broke by random UUID; now insertion/rowid order), and the Tauri shell had a pre-existing syntax error (unescaped quotes in `SYSTEM_PROMPT`, round 245) that would have failed the HP compile too — fixed and rustfmt-cleaned; UI 1427/1427 and DEMO check-ui 3222 matched, parity 16/24/4. Tests: Cargo 648 (643 unit: 108 CLI + 535 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1431/1431, DEMO check-ui 3230 executed checks, clippy/fmt clean. Screenshot `docs/screenshots/mcp-prompt.png` (DEMO). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

Round 246: Subagent runs were ephemeral here — the report joined the parent transcript, but the child's own prompt, tool calls and reply were gone once the turn ended, so there was nothing to open, audit or continue (OpenCode stores each subagent run as a child session and navigates parent \u2192 child \u2192 siblings \u2192 parent). Now every validated subagent run in a saved turn — `@agent` mention, `task` delegation, command `subtask:` — stores a real child session under its parent (`crates/core/src/sessions.rs`, `subagent.rs`, `export.rs`): `parent_session_id`/`agent_name` columns (in-place migration), title `@<agent>: <description>` (a mention titles from its task text), the child prompt stored first, then the non-system transcript on success or the failure report on failure/timeout; the system prompt is never stored, and the report header names `[child session: <id>]` (a storage failure never blocks the run and says so). Depth is exactly one — a child cannot have children, mirroring no-nesting — and children stay out of every top-level surface (session list/search, stale/prune candidates, dedupe groups, library session counts/buckets; message/payload/usage totals include them, and a separate child count is reported). Deleting or pruning a parent deletes its children; forking a child makes a top-level continuable session; continuing a child in place is refused in CLI and desktop (inspect, fork, or return to the parent — no grandchildren). Export carries the parent/agent link; whole-library backup includes children and restore relinks them under the restored parent (a lone child import lands top-level with its agent label; skip-duplicates covers children too). `--no-save`/dry-run store nothing. Desktop: a child-session bar above the composer lists the parent's children in run order and, inside a child, offers Back to parent / Previous / Next sibling / Fork to continue with an inspect-only note (send/edit/regenerate refuse); Alt+Shift+Down enters the first child, Alt+Shift+Up returns to the parent, Alt+Shift+Left/Right cycle siblings, with palette entries and a sidebar child-count badge. CLI: `boc sessions children <id> [--json]` (strict parse, completions spec 21 subcommands), `sessions show`/stats name the link and count. Honest limits: children are inspect/fork only (no continue-in-place, no background runs — a command subtask still runs synchronously before the primary, now stored), child usage still records against the parent turn, child content is not in cross-session search, the child's stored prompt is the model-facing one (a mention's attached-file context included), no worktree binding is copied to the child row, desktop live MCP still needs a catalog connect, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 245 exactly (Cargo 641: 636 unit + 5 E2E; UI 1423/1423; DEMO check-ui 3212 executed checks; parity 16/24/4). Tests: Cargo 645 (640 unit: 107 CLI + 533 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1427/1427, DEMO check-ui 3222 executed checks, clippy/fmt clean. Screenshot `docs/screenshots/child-sessions.png` (DEMO). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

Round 245: OpenCode's full-access General subagent was missing here — every child was read-only (generic/custom) or read-only-plus-web (Explore/Scout), so delegating multi-step work that edits files or runs commands was impossible and `@general` degraded to a file mention. Now `general` is a built-in in CLI + desktop (`crates/core/src/agents.rs`, `subagent.rs`, `tools.rs`): `@general` mentions, `task` delegation by `agent` name (listed by description only when it can run this turn), and command `agent: general` all resolve it; `boc agents` lists six built-ins; a Markdown/JSON `general.md` overrides it with the role forced to subagent (prompt/steps/`permission:`/`tools:`/color/hidden/disable apply, project tighten-only, disabled/hidden refuse `@mention`, an override omitting the prompt keeps the built-in's); primary/`default_agent` selection refuses it as subagent-only. Its child registry is the built-in toolset minus todo/task (read/write/edit/apply_patch/search/git/bash/lsp_diagnostics/web_fetch/web_search, plus load_skill/memory_search when shared; no MCP, no question, no memory write, no nesting) and inherits the parent turn's snapshot store, formatters, configured shell, `tool_output` limits and `watcher.ignore`, so its edits are undoable and formatted like the primary's (mention runs now inherit the turn registry context too). Safety is fail-closed: General runs only when the caller explicitly marks the parent turn Build mode (the TaskTool default is Plan, so a forgotten wiring refuses by name instead of mutating inside a read-only turn) AND a parent approval gate is attached (no gate = refusal, never ungated); every non-read-only call plus the doom-loop guard is decided by that parent gate as final authority after the child overlay/policy check (a child deny never prompts, a persisted parent deny cannot be bypassed by a child overlay allow, `--yes` answers asks, `--deny-asks` refuses, forwarded prompts serialize). Parent tool allowlist/`--exclude-tools`, global/agent `tools:` maps and policies narrow it like every child, and General runs serialize on a lock so parallel `task` calls cannot race two mutating children. Honest limits: no MCP/question/todo/memory-write in the child, no child-session navigation (reports are not stored as child sessions), its model/temperature/top_p are not applied (child runs on the turn model, reported), desktop live MCP still needs a catalog connect, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 244 exactly (Cargo 640: 635 unit + 5 E2E; UI 1419/1419; DEMO check-ui 3209 executed checks; parity 16/24/4). Tests: Cargo 641 (636 unit: 106 CLI + 530 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1423/1423, DEMO check-ui 3212 executed checks, clippy/fmt clean. Screenshot `docs/screenshots/general.png` (DEMO). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## LSP diagnostics, web tools, image attachments

- **LSP (core `lsp`).** `lsp_diagnostics` is a built-in tool, not
  read-only: spawning a language server can execute project code
  (rust-analyzer's cargo check runs build scripts/proc macros), so
  plan mode and subagents never get it and the permission defaults
  ask before first use. Per call it resolves the server binary
  (PATH, or `BOC_RUST_ANALYZER` / `BOC_TYPESCRIPT_LANGUAGE_SERVER`)
  and goes through `LspPool`: one long-lived server per
  (canonical root, language, binary), process-global for the tool
  so it stays warm across agent turns (each turn builds a fresh
  registry). The pool serializes calls per server, runs different
  servers in parallel, caps at 4 (LRU idle eviction; busy servers
  never killed mid-call — the cap is soft), reaps servers idle
  past 5 minutes via a background task, and evicts+respawns once
  when a pooled server has died. Documents stay in sync with disk
  on every call (`didOpen` new, full-text `didChange` changed —
  including files opened by earlier calls — `didClose` vanished,
  `didSave` to nudge cargo check; up to 50 project files), latest
  `publishDiagnostics` per URI wins, and an unchanged, settled
  project answers from cached diagnostics without waiting. It
  refuses `workspace/applyEdit`, answers `workspace/configuration`
  with nulls, and shutdown is `shutdown`/`exit` (kill after 2s);
  `collect_diagnostics` remains as the one-shot spawn+shutdown
  wrapper, and `boc lsp` shuts its pool down on exit. Settling is the
  subtle part, verified against a real rust-analyzer: it publishes
  an initial (often empty) set, reports `experimental/serverStatus`
  quiescent, and only then publishes cargo-check results — so with
  serverStatus the tool requires quiescent plus a later publish
  (then a quiet period) or a 3s grace; without it
  (typescript-language-server) every opened file must have
  published and gone quiet. A timeout marks the report possibly
  incomplete; a missing binary is an error carrying the install
  command, never an empty "no problems" report.
  `typescript-language-server` also needs a TypeScript 5 install:
  `find_tsserver` locates the project's
  `node_modules/typescript/lib/tsserver.js` or a sibling global
  install and passes it as `initializationOptions.tsserver.path`.
  Diagnostics outside the project root are counted and omitted.
  Unit tests cover framing, URI round-trip, formatting, the
  unavailable path, a fake LSP server end-to-end, and pooling
  (spawn-counting fake: reuse + didChange sync + cached fast path,
  idle eviction/respawn, dead-server respawn, capacity eviction);
  two ignored
  tests run the real servers when installed. `boc lsp [path]` is
  the user-invoked direct route (no prompt — the user asked).
  Round 43: diagnostics are data first — core `LspReport`
  (language, files opened, elapsed, `complete`, outside-root
  count, diagnostics sorted as the text prints them) behind
  `LspPool::collect_report` / `LspDiagnosticsTool::diagnose`;
  the agent tool and plain-text CLI render that exact report
  (`LspReport::render`, line-capped for display), and
  `boc lsp [--language …] [--timeout <secs>] [--json]` emits it
  untruncated with server availability. The same round made
  `doctor`/`worktrees`/`diff`/`web`/`update`/`import` strict
  parsers with `--json` (see CHANGELOG); text output unchanged.
- **Web (core `web`).** `web_fetch`/`web_search` are built-ins,
  not read-only (network egress), permission-ask by default with
  the exact URL/query as the prompt detail (`tool_detail` pins
  the URL/query as the gate resource before its generic scan,
  round 350, so a `description` label cannot become the
  resource). Round 350: `web_fetch` takes OpenCode's
  `format` (`markdown`/`text`/`html`) and `timeout` seconds
  (documented max 120) — unset keeps readable text and the
  configured client timeout byte-identically (OpenCode's
  markdown/30s defaults not adopted), a requested timeout
  only shortens (capped at the configured value, cap named
  in the header), junk/unknown arguments refuse by name
  unechoed, `boc web fetch --format/--timeout` mirrors it.
  Fetch: http/https only, no URL credentials, host must
  not be or resolve to loopback/private/link-local/CGNAT/
  documentation/multicast/reserved addresses (198.18.0.0/15 is
  allowed — fake-IP DNS maps public names there and it does not
  route to LAN services), redirects followed manually (max 5)
  with per-hop re-validation, 2 MiB body cap, HTML reduced to
  text with links kept (or hand-rolled Markdown / capped raw
  HTML when `format` asks), binary content types refused in
  every format, 30k-char
  output cap. Residual, stated in the module docs: DNS is checked
  pre-connect and resolved again by reqwest, so TTL-racing
  rebinding is not fully excluded. Search: DuckDuckGo lite HTML
  (keyless; captcha/202 becomes an honest error) or SearXNG JSON
  via `BOC_SEARXNG_URL`; both parsers are fixture-tested and the
  live fetch/search were verified from the CLI. Every result is
  prefixed with an untrusted-content header. The agent registry
  always uses the strict config; `allow_private` exists only for
  tests and the user-invoked `boc web --allow-private` flag.
  reqwest uses native root certificates
  (`rustls-tls-native-roots`) so system/proxy CAs are honoured —
  this also applies to the provider client.
- **Images (core `types::ImageAttachment`).** `Message.images`
  (serde-default, skipped when empty, so old stored payloads load
  unchanged) carries base64 + media type + optional name.
  `validate_image_attachments` enforces count (4), per-image
  (5 MiB) and total (10 MiB) caps, the PNG/JPEG/GIF/WebP
  allowlist, decodable base64, and magic bytes matching the
  declared type; the shell validates before storing, the UI
  mirrors the caps for fast feedback. `provider::message_to_wire`
  renders a user message with images as multi-part content (text
  part when non-empty, then `image_url` data-URL parts) — a
  text-only model rejects it and the error surfaces. Images
  persist in the session JSON, so reload/edit/regenerate keep
  them (`prepare_rerun` returns them; edit is text-only);
  compaction estimates ~1024 tokens per image and summaries name
  attachments instead of dumping base64; Markdown export writes a
  placeholder, JSON export keeps the data. The UI stages
  attachments in the composer (button/paste/drop, removable
  chips), renders thumbnails only for allowlisted types with
  base64-shaped data, and counts image-only user messages in
  edit/regenerate ordinals. DEMO scenes `?scene=attachments` /
  `?scene=tools` draw their image in-browser and label the mock
  tool output.

## Worktree sessions, hunk review, terminal tabs

- **Worktrees (core `worktrees`).** A worktree session is an
  ordinary session whose `project_path` is a linked git worktree,
  plus persisted `worktree_repo`/`worktree_branch` metadata (SQLite
  columns added by in-place migration; old databases keep their
  sessions). Creation makes branch `boc/<slug>` and checkout
  `<repo>.boc-worktrees/<slug>` — a sibling of the repo, never
  nested, so the main checkout stays clean — uniquifying slug/branch
  collisions with `-2`, `-3`, … and validating the base ref
  (no leading `-`, no whitespace/`..`, must resolve to a commit).
  It starts at that committed base: uncommitted main-checkout
  changes are not carried over, and the UI/CLI say so. Listing
  parses `git worktree list --porcelain` (pure, fixture-tested)
  and optionally counts dirty files per checkout. Removal refuses
  the main checkout, bare and (unforced) locked/dirty worktrees;
  branch deletion is opt-in, `boc/*`-only, and `git branch -d`
  (unmerged branches are kept and reported, never `-D`).
  `prune_worktrees` wraps `git worktree prune`. Git runs directly
  (no shell), fixed argv, `GIT_TERMINAL_PROMPT=0`, drained pipes,
  60s timeout; checkout can run repo-configured smudge filters
  like any `git worktree add`. There is deliberately **no agent
  tool** for creating/removing worktrees. Manual project-folder
  retarget clears the binding (the checkout stays); removing a
  worktree retargets bound sessions at the repo root, transcripts
  kept, snapshot stores dropped; deleting a session leaves the
  worktree untouched. Session search indexes the branch.
- **Hunk review (core `diff` + `snapshots`).** `diff_hunks`
  groups `similar` ops with 3 lines of context (changes closer
  than twice the radius merge, unified-diff style) into structured
  hunks with line numbers; `apply_hunk_decisions` reconstructs
  text keeping accepted hunks' new lines and rejected hunks' old
  lines by joining original line slices, so all-accepted is
  byte-identical to the new text and all-rejected to the old —
  missing trailing newline included (all unit-tested, incl.
  created/deleted files and pure insertions). The snapshot store
  exposes only the **latest** captured edit for review (older
  snapshots stay whole-edit undo/redo, keeping the stack
  coherent): keep-all writes nothing, partial rejection rewrites
  the file and updates the snapshot's `after` (Undo → original,
  Redo → exactly what was kept), reject-all is Undo (created files
  are removed; Redo recreates). Stale snapshot ids, wrong decision
  counts, paths outside the project root (even forced) and —
  unless forced — files diverged since the edit all refuse.
  `bash` changes are not captured and arbitrary `git diff` output
  is not reviewable in the UI; `boc diff apply` runs the same
  reconstruction between two files.
- **Terminal tabs (core `terminal`).** `TerminalManager` owns up
  to 8 PTY sessions behind interior mutability, addressed by
  monotonic `term-N` ids that are never reused in a run; the cap
  is checked before spawning so a refused tab leaks no process.
  Each tab has its own shell/cwd/dimensions/title (rename trims
  and caps at 40 chars); exited tabs remain listed as not alive
  until closed; close kills, double-close is a no-op `false`.
  The shell pumps each tab's output as `terminal://output`
  `{id, data}` and exit as `terminal://exit` `{id}`; the UI keeps
  output/ANSI/history per tab. Tabs are in-memory only — closing
  the app kills every shell — and the panel remains a coloured
  log view, not a full terminal emulator.

## MCP connect

Catalog entries declare their auth kind (`oauth`, `api_key`, `none`) and
transport (`streamable-http`, `sse`, `stdio`). Connect always installs
the entry into `mcp.json` first — no secrets are ever written there.
Then:

- **Local (stdio):** the server is spawned in the project root,
  handshaken (`initialize`), and its tools listed. It stays connected
  for the app run; disconnect stops it. Its tools are exposed to the
  agent (below).
- **Remote OAuth:** protected-resource + authorization-server discovery,
  dynamic client registration as a public client, PKCE S256, system
  browser, loopback redirect listener, code exchange. Tokens (and any
  server-issued client secret) go to the OS keyring; only non-secret
  registration state (client_id, issuer, resource, scopes) is kept in
  `config.json`. Expired tokens are refreshed when a refresh token
  exists. The user never edits JSON or pastes a token. After
  sign-in the shell immediately connects over streamable HTTP with
  the bearer token, so completion normally ends `connected`; if
  that connect fails it ends `authenticated` with the error, and
  Connect retries with the stored (refreshed if needed) token.
- **Remote no-auth:** connects straight away over streamable HTTP.
- **Legacy SSE / token-env:** installed only — core has no SSE
  transport and no token source is wired for token-env entries, and
  the result message says so. No current catalog entry uses either.

Connected tools reach the agent through core's adapter
(`boc_core::mcp::client`): each tool becomes an agent tool named
`mcp__<server>__<tool>` (sanitised, de-duplicated), carrying the
server's description (prefixed `[MCP <server>]`) and input schema;
executing it calls `tools/call` with the server's original name and
flattens the result to text (`isError` results become tool errors).
The shell registers every live server's tools into each turn's
registry, so connect/disconnect between turns takes effect on the
next turn, and the permission gate treats MCP names as unknown —
"ask" by default, "Always allow" persists per namespaced name.
Round 53 closed the headless gap in that picture: a CLI turn used
to register no MCP tools at all, however much was installed. Core
`mcp::installed_servers` merges `mcp.json` with `config.json`'s
`mcp` map (`mcp.json` wins per duplicated id so an OAuth
registration stub cannot shadow the real entry; a disable in
either file sticks; broken entries carry a named problem instead
of hiding the rest), `boc mcp installed [--json]` lists that set
read-only with secrets counted, never shown, and build-mode
`boc chat` connects every enabled server in parallel — stdio
rooted at the session folder, remote with a configured bearer
header or the app's unexpired keyring OAuth token (no browser
sign-in or refresh headlessly; missing/expired skips with the fix
named) — registering the same namespaced, permission-gated tools
and shutting servers down after the turn. Plan mode and
`--no-mcp` spawn/contact nothing; one down/broken/unsigned server
warns and is skipped. The shell still connects only on click, so
"installed" in the app and "connected" in a CLI turn are
deliberately different states, each labelled as itself.

Round 54 added the off switch that auto-connect needed:
`boc mcp disable|enable [--json] [--dry-run] <id>`
(core `mcp::set_installed_enabled`) writes `"enabled": false`
into every file naming the server — or removes it from both,
absent being the enabled default — as a raw-JSON edit, so
unknown keys and env/header secrets are preserved without ever
being printed. Both files are validated before either is
written (temp file + rename, mode preserved; both temps are
prepared before either rename, and a failure between renames
still leaves the server disabled overall, never silently
enabled); unknown ids, wrong-typed entries and broken files
are refused by name, no-ops and dry runs write nothing, and
enabling a broken entry reports its problem. It is not
uninstall: the entry and keyring OAuth tokens stay, and
`enable` undoes it exactly. Catalog reinstall
(`mcp::install`, shared by CLI connect and the shell's click)
now preserves an existing disable instead of overwriting it,
so an explicit live connect in the app does not silently
re-enable automatic headless connection.

Round 55 added uninstall: `boc mcp remove [--json] [--dry-run]
[--yes] [--forget-sign-in] <id>` (core `mcp::remove_installed`)
previews by default — what would be lost, by count only, and
catalog-vs-custom finality — and `--yes` deletes the entry from
every file naming it, both files validated first (a broken
entry is removable; a broken file, or a config.json that does
not type-check after the removal, is refused). Keyring sign-in
tokens are kept unless `--forget-sign-in` deletes them
(`keyring_store::has_mcp_sign_in` presence-only; the CLI probes
the keyring before removing anything, and the preview never
reads it). CLI-only; the shell's Disconnect still only
stops/signs out and keeps the entry.

Round 56 added the probe: `boc mcp check [--json]
[--timeout <secs>] [<id>]` runs `initialize` + `tools/list`
through `installed_mcp_client`, the one client builder now
shared with headless chat (stdio env to the child only,
bearer header or stored OAuth token, no browser sign-in or
refresh), in parallel, then shuts each server down — no tool
called, no model contacted, nothing written. No id checks
every enabled server with disabled ones skipped uncontacted;
a named disabled server is probed once and stays disabled;
`problem()` entries are reported without spawning. Exit 1
when any checked server fails; server-supplied names are
sanitized and error URLs redacted. CLI-only.

Round 57 added the custom-server write path: `boc mcp add`
(core `mcp::add_custom`) installs a non-catalog stdio command
(after `--`, verbatim) or streamable-HTTP `--url` into
`mcp.json` only, validated with the connect path's rules.
Secret values arrive resolved from named environment
variables by the CLI — never argv — and appear in neither the
report nor `Debug` (names/counts only); `--oauth` records
auth with no token, `--disabled` starts non-auto-connecting,
`--dry-run` creates nothing. Catalog ids and ids already
named in either file are refused before any write, so an add
can never silently overwrite env/headers or an OAuth
registration. CLI-only.

Cards therefore say "connected — N tools exposed to the agent; each
call asks permission first", and for a merely signed-in server,
"signed in, not connected in this run — tools not exposed yet"
with a Connect button. The adapter and transports are unit-tested
in core (mock transports/servers); the shell wiring is type-checked
but, like the rest of the shell, not yet compiled or verified
end-to-end.

## Parser performance + hardening (round 16)

Hot parsers were profiled with `crates/core/examples/perf_parsers.rs`
(std::time, best-of-5, release; no criterion dependency):
`cargo run --release -p boc-core --example perf_parsers`.
Payload: 2,500 SSE deltas (164 KiB), 1,000 small LSP messages, one
1 MiB LSP message fed in 1 KiB chunks. A/B on the same (loaded)
VM, old vs new code:

| Case | Before | After |
| --- | --- | --- |
| SSE whole payload | 5.24 ms | 3.80 ms |
| SSE 64-byte chunks | 5.75 ms | 4.41 ms |
| SSE line by line | 5.51 ms | 3.93 ms |
| LSP 1,000 msgs, one feed | 1.63 ms | 1.58 ms |
| LSP 1 MiB, 1 KiB feeds | 5.86 ms (unloaded baseline) | 0.42 ms |

What changed: the SSE parser parsed every chunk's JSON twice
(once to check validity, once to dispatch) and drained its line
buffer per line (O(n^2) memmove on one big chunk); it now parses
once and scans by offset. The LSP framer rescanned the whole
buffer for the header terminator on every feed and drained per
message; it now caches the parsed header while a body arrives
and drops consumed bytes once per feed. Absolute numbers move
with VM load; the A/B deltas are the claim.

The same pass capped every unbounded peer-controlled buffer
(SSE line/stream, LSP header/message, MCP stdio line + channel,
MCP HTTP body, provider response bodies), redacted the provider
API key from `Debug`, added provider connect/read timeouts, and
made custom-provider `http://` loopback-only. Deterministic
seeded fuzz/property tests for SSE/LSP/MCP/OAuth/web parsers
live in `crates/core/src/fuzz_tests.rs`. Full write-up:
[SECURITY-AUDIT.md](SECURITY-AUDIT.md).

## Question tool (round 218, parity row 30)

Core `question` (`crates/core/src/question.rs`): strict
argument parsing (1–4 questions, 2–8 options, duplicate
labels/unknown keys refuse by name), answer validation
against the questions asked, and a `QuestionTool` bound
to a caller-supplied answer callback. It is deliberately
not in `ToolRegistry::with_builtins` — only a surface
with a human present registers it (desktop modal via
`question_request` event + `respond_question`, CLI only
when stdin is a terminal), so subagent children and
piped/scripted CLI turns never offer it. Read-only, so
plan mode may ask. Dismissal/timeout cancels with an
error result stating no answer was given; `--yes`/
`--deny-asks` never answer it. Permission `question`
defaults to allow (pre-218 rule files included); a
persisted deny/ask or a custom agent's
`permission: {question: deny}` / `tools: {question:
false}` still applies. Round 352: OpenCode's `custom`
(default true) — `custom: false` restricts answers to the
listed labels, enforced in `validate_answers` (the modal
hides the field, the CLI re-prompts), dismissing still
cancels; the permission detail is a count
(`question (N question(s))`), never the question text. Parity counts after this round:
16 present / 22 partial / 6 missing (`docs/PARITY.md`).

## Desktop custom-agent picker (round 219, parity rows 2 + 13)

Core `agents::resolve_primary_agent` is the shared
selection validation (Default/build, plan, task
refuses, unknown/disabled/subagent-only refuse by
name, hidden still resolves when named); the CLI's
`--agent` and the desktop picker both sit on the same
discovery (`discover_agents`). The shell's
`list_custom_agents` returns picker DTOs only (name,
description, kind, model, steps, source, permission
rule count, disabled tool names, warnings — no prompt
body, no permission patterns). `send_message` /
`edit_message` / `regenerate_message` take
`agent: Option<String>`; `run_turn` re-resolves it
against the session project before sampling, model
validation, storage or truncation, then applies:
prompt as the first appended system section
(`CustomAgent::system_prompt_section`, never stored,
also prepended to subagent children's extra prompt),
`steps` via `AgentLoop::with_max_steps`,
temperature/top_p over standing config, the
`permission:` overlay on the persisted gate
(tighten-only for project agents; stripped with
`PermissionGate::without_overlay` before the gate
returns to app state, so it cannot leak into later
turns), and `tools:` removal after MCP registration
with the `task` child narrowed via
`CustomAgent::child_tool_allowlist` under the same
overlay. The Plan/Build mode is orthogonal (plan =
read-only surface regardless of agent); the desktop
model picker is the explicit model selection and
wins over frontmatter `model:` — the UI switches it
visibly on agent choice when the model is listed.
The UI picker (`#agent-select`, EN/AR) persists the
name locally, refreshes on session switch, falls
back to Default with a toast when a selection stops
resolving, captures the agent on queued prompts
like the mode, and changes only the next turn when
used mid-turn (it never answers a waiting
permission/question prompt). DEMO mirrors the DTO
and refusals with mock agents, labelled. Parity
counts unchanged: 16 present / 22 partial / 6
missing.

## `@mention` subagent invocation (round 220, parity rows 2 + 3)

Core `mentions::parse_mention_tokens` returns every
`@token` with byte spans and quoted-ness;
`agents::parse_agent_mentions` resolves bare tokens
against the discovered catalog: enabled non-hidden
`subagent|all` agents and `@task` invoke (deduplicated,
cap 4, task text = message minus invocation tokens),
disabled/hidden/primary-only and `@build`/`@plan`
refuse by name, unknown tokens stay `@file` mentions
(`expand_mentions_excluding` keeps agent tokens out of
file expansion; `@"name"` is the same-named file).
Code-span/fence, email-glued and `@@` tokens never
invoke. `subagent::TaskTool` is the single child
runner: `with_custom_agents` keeps enabled
`subagent|all` agents for the tool's `agent` argument
(visible ones listed by name+description, hidden
resolvable when named, strict argument validation)
and `execute_mentioned` runs the same machinery for
manual invocation. A named child gets the agent
prompt as first appended section, `steps` capped
under the requested budget, `tools:` narrowing the
read-only registry, and its `permission:` overlay
layered over the primary's (`PermissionOverlay::layered`:
any deny denies, any ask asks, an allow loosens only
from a may-loosen layer with no sibling ask/deny);
`model:`/temperature/top_p are not applied. CLI and
shell share one `Arc<TaskTool>` between registry
delegation and mentioned runs, validate the mention
posture before storage/spawn/contact (primary
disabling `task`, tool restriction, `task` deny,
`--deny-asks` vs ask, empty task, child prompt cap),
run mentioned children sequentially after storing the
typed message, append
`agents::agent_mention_reports_section` to the
model-facing prompt only (compacted persistence
restores the typed text), and surface outcomes as
chips/`agent_mentions` event/JSON line. A mention
raises no permission prompt of its own; the UI `@`
menu (agents first) stays closed while a
permission/question prompt waits. Parity counts
unchanged: 16 present / 22 partial / 6 missing.

## JSON-config agents, colour, global dir (round 221, parity row 2)

Core `agents::discover_agents_with_global` is the
one discovery path (the `discover_agents` wrapper
resolves `OPENCODE_CONFIG_DIR` / `OPENCODE_CONFIG`
/ `<home>/.config/opencode`): project Markdown
(`.boc/agents`, `.opencode/agent(s)`) > project
JSON (`.opencode/opencode.jsonc|json`,
`opencode.jsonc|json`) > user Markdown
(`<config>/agents`) > user JSON
(`<config>/config.json`) > `OPENCODE_CONFIG` file
> global Markdown (`agent/`, `agents/`) > global
JSON — first name wins, Markdown over JSON.
`agents::parse_agent_json` validates the
`"agent"`/`"agents"` maps strictly (same fields
as frontmatter plus `prompt`/`maxSteps`; warnings
by field/key name, values and permission patterns
never echoed; `variant`/`options` warn).
`AgentSource::may_loosen` is the trust boundary:
only `User`/`GlobalOpencode` overlays may loosen,
project sources (Markdown or JSON) tighten only.
Prompt `{file:...}` references canonicalize
inside the config file's directory tree;
`{env:...}` stays literal. Symlinked/oversized
(1 MiB) config files are collected errors.
`config::AppConfig` carries `agent`/`agents` raw
so saves and `boc import` preserve them;
inspection/get expose names only and wholesale
edit refuses. `CustomAgent.color` is normalized
in core (`#rrggbb`/theme name) and re-validated
by the UI's `agentColorCss` before it reaches a
style (picker `#agent-color-dot`, `@` menu dot);
the shell DTOs carry it beside counts/tool names,
never prompt bodies or patterns. Providers/MCP
in project config remain import-only. Parity
counts unchanged: 16 present / 22 partial /
6 missing.

## Formatters (round 222, parity row 17)

Core `formatters` (`crates/core/src/formatters.rs`):
`discover_formatters` merges the `"formatter"`
key across layers per turn — global
`~/.config/opencode` (`OPENCODE_CONFIG_DIR`),
then an `OPENCODE_CONFIG` file, then user
`config.json` (trusted: may enable, disable,
reset to built-ins with `true`, or merge named
entries field-by-field), then project
`.opencode/opencode.json(c)` and
`opencode.json(c)` (tighten-only: `false` or
per-name `disabled: true`; enabling/redefining
ignored with a warning). That asymmetry is the
trust boundary, same shape as custom agents:
a formatter command is code execution, and
several built-ins load project config that can
itself be code, so a checkout cannot switch
them on. 25 built-ins in OpenCode's registered
order with requirement detection confined to
the project root (package.json dependency,
biome/clang-format/ruff/ocamlformat config,
composer Pint); custom entries follow in name
order. `FormatterSettings::format_file` tries
each final-extension (case-sensitive) match
whose executable resolves (project-local
`node_modules/.bin`/`vendor/bin`, then PATH)
until one exits successfully (30s, kill on
timeout); failures surface as name + exit
status only — argv, environment values and
formatter stderr are never echoed, and
summaries carry program name, argument count
and environment key names only.
`tools::ToolContext::format_after_write` runs
it inside `write_file`/`edit_file` after the
write and before the snapshot commit, so
undo/redo/diff commit the formatted content;
registries without settings (subagent children
included) never format. CLI and shell discover
per turn and install via
`ToolRegistry::with_formatters`; `boc
formatters [list] [--json]`, the chat dry-run
preview and Settings → Project context
(`FormattersDto` in the project-context DTO)
report the effective state. `config::AppConfig`
carries `formatter` raw so saves/`boc import`
preserve it; inspection/get expose names only.
Parity counts after this round: 16 present /
23 partial / 5 missing.

## MCP resources/prompts (round 223, parity row 11)

Core `mcp::client` captures `initialize`
capabilities. `ConnectedMcpServer::agent_tools`
appends synthetic catalog tools
(`list_resources`/`read_resource`/
`list_prompts`/`get_prompt`) for advertised
capabilities only, raw names joining the same
agent-name disambiguation as real tools, so CLI
and shell registration pick them up unchanged.
Listing (`resources/list`,
`resources/templates/list`, `prompts/list`) is
lazy, cursor-paginated (100 pages), deduped and
capped at 1000 entries with unusable
server-supplied strings dropped (control
characters, oversized); `resources/read` and
`prompts/get` validate strictly and never echo
URIs or argument values in errors. Catalog tools
do not opt into `read_only`, so plan filtering
and subagent child registries exclude them and
the permission gate defaults to ask. Results are
flattened under a server-supplied-untrusted-data
header; `blob` payloads become placeholders and
prompt messages keep server-claimed roles as
labels — nothing is injected into the transcript
as a system/user message. `boc mcp check` probes
the lists and reports flags + names/counts only
(catalog failure = warning, tools still ok); the
shell DTO carries `supports_resources`/
`supports_prompts` flags for the MCP card.
Parity counts after this round: 16 present /
24 partial / 4 missing.

## Small model (round 224, parity row 9)

Core `small_model` discovers the effective
`"small_model": "<provider>/<model>"` per turn
from trusted layers only (user `config.json` >
`OPENCODE_CONFIG` file > global
`~/.config/opencode` / `OPENCODE_CONFIG_DIR`;
project `opencode.json(c)` is read only to warn —
titles/summaries carry conversation content, so a
checkout cannot redirect them, the formatter trust
shape). Discovery mirrors formatter/agent loading:
symlinked/oversized/unparseable files warn and
contribute nothing, malformed values warn by field
without echoing the value. `resolve_small_model`
applies the shared provider resolution plus the
endpoint safety rule (https, http loopback only);
unknown provider / missing base URL / unsafe
endpoint warn by provider name and fall back.

`AgentLoop::with_small_provider` routes compaction
summaries to the small provider (`chat_plain`, so
no reply-shape ask), falling back to the turn
provider and then the extractive summary.
`generate_session_title` sends a bounded excerpt
of the first exchange as data, time-bounds the
call, and sanitizes the reply (one line,
decoration stripped, 60-char cap, placeholders
refused). CLI titles a new saved session without
`--title` after a successful turn (result-line
`title` in `--json`); the shell titles only a
placeholder "New session" after its first turn
and returns `session_title` for the sidebar.
Neither surface answers a permission/question
prompt, retitles continued/forked/ephemeral/
named sessions, or sends turn sampling on the
small call (Experiential Labs never receives
minimal/medium or `parallel_tool_calls`).
Settings → Project context carries a
`small_model` DTO (configured/source/provider/
model/warnings; no key or endpoint). Small-model
calls are non-streaming and not usage-recorded,
like compaction summaries before this round.

## Built-in agent override (round 225, parity row 2)

`agents::builtin_agent` / `effective_agents`
merge discovery over the built-ins: a catalog
entry named `build`/`plan`/`task` replaces that
built-in in listings and resolution, never
duplicating it. Parsers force the built-in kind
and inherit description (Markdown prompt may be
empty); a widening `mode:` warns. Primary
resolution is mode-aware
(`resolve_primary_agent_for_mode`): Default
selects the build override, plan mode the plan
override (`PlanCustom`), explicit build/plan
likewise, custom selections replace rather than
layer, and a disabled override refuses its mode.
The CLI resolves this before stdin is consumed
and guards the model: an automatically-applied
project override's `model:` is reported, not
applied. The shell resolves Default + toggle the
same way; DTOs carry `overrides_builtin` (counts
and names only). `TaskTool` partitions the task
override out of `custom_agents` (even disabled,
so generic delegation refuses instead of falling
back) and runs it for absent/`task` delegation
and `@task`, layered over the primary overlay,
read-only child unchanged.

## Live merged trusted config (round 226, parity rows 5/6)

`merged_config::discover_merged_config` builds
the effective config per turn/listing: global
OpenCode config (`OPENCODE_CONFIG_DIR` else
`~/.config/opencode`, jsonc preferred), then
`OPENCODE_CONFIG`, then user config, later
layer winning field-for-field for providers
(name/base URL/key/headers/models), default
model and small-model listing; trusted MCP
servers ride beside it and
`mcp::installed_servers_with_trusted` overlays
user `mcp.json`/`config.json` entries on them
(disable in any layer sticks). The merged view
is in-memory only — saves always write the
user file alone. Project provider/mcp/model
keys are ignored with a warning (endpoint =
conversation-content destination, MCP entry =
command; only trusted layers may choose).
`{env:NAME}` substitutes at discovery (provider
headers keep reference form until
`provider::resolve_headers` at client build);
`{file:...}` is never read. Summaries
(`MergedConfig::summary`) carry ids, sources
and header names only. CLI chat/models/mcp/
doctor and the shell (`effective_merged`,
picker over `resolved_providers`, `is_default`
marking, Settings DTO) all consume the same
discovery; desktop live MCP remains catalog
connect only.

## Provider lists + MCP timeout/headers (round 227)

`AppConfig::provider_disabled_reason` is the one
enforcement predicate (disabled wins over the
allowlist; an empty allowlist is the merged
intersection that shares nothing).
`merged_config` unions `disabled_providers` and
intersects `enabled_providers` across global,
`OPENCODE_CONFIG`, user and project layers —
project may only tighten, unlike
provider/mcp/model keys — normalising a single
layer's empty allowlist away with a warning.
CLI chat/agent/command/small-model resolution,
`boc models`, doctor, dry-run and the shell
picker/send all consult the merged config, so a
disabled provider is never contacted and never
silently replaced. MCP entries carry
`timeout_ms` + headers through
`parse_installed_entry`, user `config.json`
(`McpServerConfig`), trusted-layer overlay and
import; `InstalledMcpServer::problem` refuses
reserved headers, non-Bearer `Authorization`
and out-of-range timeouts by name, and
`HttpTransport::with_headers` re-validates
before sending. Effective timeout: explicit
check override, else configured, else 120s.
Header values travel only to the transport;
summaries/listings carry names only.

## Top-level config permission (round 228)

`merged_config` also parses each layer's
top-level `permission` (via
`agents::parse_permission_json`, shared with
JSON agents) into one `PermissionOverlay`
layer per config file: global,
`OPENCODE_CONFIG` and user `config.json` may
loosen; project root/`.opencode` layers are
tighten-only. `MergedConfig::permission_overlay`
carries the composed layers (restriction
sticks across layers, unlike field-for-field
later-wins) plus `permission_layers` summaries
(source/tools/counts/trust — patterns never
leave the overlay). CLI `turn_permission_overlay`
and the shell mirror layer the selected agent's
map over the config layers; primary turns,
mention validation and subagent children share
it, and `without_overlay` still strips it
before the shell gate returns to state, so it
is per-turn and never persisted.
`AppConfig::permission` keeps the raw value for
save/import round-trips; inspection and
`boc config get` show the redacted
tool-names-only form.

## default_agent (round 229)

`merged_config` carries the effective
`default_agent` + source + from-project flag:
user `config.json` > `OPENCODE_CONFIG` >
global; project root/`.opencode` is a
candidate only when no trusted layer sets
one (a superseded project value warns).
`agents::resolve_default_agent` is the one
resolution path for CLI and shell: explicit
`--agent`/picker selection never reaches it,
explicit Plan mode replaces a custom
default, `plan`/`build` defaults resolve
through the override-aware primary
resolution, and unknown/hidden/disabled/
subagent-only/`task` values warn and fall
back to the mode's built-in/override. A
project-sourced default may name only a
project or built-in agent (never a
user/global agent whose overlay may loosen);
the CLI model-redirect guard covers
automatically applied project agents
(override or default) alike. The shell
returns a `DefaultAgentDto` with the picker
list and `from_default` on the turn DTO;
nothing is persisted.

## Per-agent variant/options (round 230)

`agents::AgentModelOptions` is the allowlisted
subset of OpenCode's provider-passthrough agent
options, parsed from Markdown frontmatter
(`variant:`, `options:` block/flow, top-level
passthrough keys) and JSON agents (`variant`,
`options`/`providerOptions`, top-level keys),
snake_case and camelCase, plus V2
`model#variant` splitting. Every value is
validated by the same `provider` validators the
flag/config surfaces use; reserved keys
(model/messages/tools/headers/apiKey/…) and
unknown keys warn by name with values never
echoed, and stop sequences are never serialized
into listings. `CustomAgent::apply_sampling`
layers the agent over resolved flag/config
sampling (explicit per-turn choices win;
top-level temperature/top_p beat options;
options reasoningEffort beats a reasoning-level
variant) with source `agent`; CLI and the shell
both call it before `guard_sampling_for_preset`,
so Experiential Labs still refuses
minimal/medium and strips `parallel_tool_calls`.
`verbosity` is a new `SamplingParams` field
(agent `textVerbosity`), carried through
`ChatRequest`/`OpenAiProvider` like the other
controls; no flag/config key sets it yet.
Subagent children keep turn sampling.

## JSON-config custom commands (round 231)

`commands::parse_command_json` parses one
`"command"`/`"commands"` entry (OpenCode V1/V2
spellings; `"command"` wins when both name one
command, as `"agent"` does for agents) with the
same strictness as JSON agents: `template`
required (≤64 KiB), wrong-typed fields warn by
name with values never echoed, unknown keys
warn by name. `agent: plan|build` sets the turn
mode; a custom agent name lands in the new
`CustomCommand::agent` / `ExpandedCommand::agent`
and warns as not applied (expansion runs after
agent resolution in CLI and shell, so the turn
keeps its selected agent); `subtask`/`subagent:
true` warns not supported, `false` is silent.
A whole-template `{file:<path>}` is confined to
the config file's directory tree (canonicalized);
`{env:...}` is left literal. Discovery
(`discover_commands_with_global`, env/home
resolution shared with agents) layers project
Markdown > project JSON (`.opencode/
opencode.json(c)`, then `opencode.json(c)`) >
user Markdown/JSON > `OPENCODE_CONFIG` > global
Markdown/JSON > plugins, first name wins;
symlinked/oversized (>1 MiB)/unparseable config
files are skipped whole with one collected
error. `AppConfig` carries `command`/`commands`
raw (import preserves them; inspection and
`boc config get` show names only; wholesale
set/unset refuses). The shell DTO and
`boc commands list --json` gain `agent`; bodies
still never leave core in listings.

## Live merged instructions array (round 232)

`merged_config::parse_instructions_layer`
validates each layer's `instructions` array
(strict types, ≤64 entries/layer, ≤128 total;
URL and `{env:…}`/`{file:…}` entries dropped
with layer-named warnings, values never
echoed) into `MergedConfig::instructions`:
global, `OPENCODE_CONFIG`, user, then project
(`.opencode` file, then root file) — combined,
not later-wins, matching OpenCode.
`instructions::load_instructions_with_configured`
loads them after the `AGENTS.md` chain in
listed order under the shared budget:
relative paths/globs against the project root
then repo-bounded ancestors (bounded sorted
glob walk via `tools::glob_match`, ≤32
matches/entry, symlinked dirs never followed),
`~/…`/absolute only for trusted entries, and
untrusted (project) files canonicalized and
confined to the base tree they resolved in.
Duplicates of already-loaded files, missing
files and empty globs land in `errors`.
`AppConfig` carries `instructions` raw
(import preserves it; inspection/`config get`
show entries with URL entries redacted;
wholesale set/unset refuses). CLI chat +
`boc instructions`, the shell turn runner and
`list_project_context` (DTO gains `source`)
and doctor (counts only) consume the same
merged entries; nothing is persisted.

## Live merged compaction config (round 233)

`merged_config::parse_compaction_layer`
validates each trusted layer's `compaction`
object (strict types; `reserved` 0–2,000,000;
other keys — `preserve_recent_tokens`,
`tail_turns`, `buffer`, `keep`, typos — warn
by name, values never echoed) into
`MergedConfig::compaction`
(`compaction::CompactionSettings`, per-field
sources): global, then `OPENCODE_CONFIG`,
then user `config.json`, field-for-field;
`OPENCODE_DISABLE_AUTOCOMPACT` /
`OPENCODE_DISABLE_PRUNE` then force their
field false. A project `compaction` is
ignored with a warning in
`warn_project_keys` — summarizing/pruning
history is the user's call, not a checkout's.
`CompactionSettings::resolve(window)` yields
`None` for `auto: false` (shells call
`without_compaction`; manual compaction never
consults it) or a `CompactionConfig` whose
threshold is `window - reserved` (100k
default minus reserved when the window is
unknown, floored at 1,000) and whose `prune`
flag makes `AgentLoop::maybe_compact` call
`compaction::prune_old_tool_outputs` first:
oldest large tool outputs outside the kept
tail become labelled placeholders until the
estimate fits, and only a still-over
transcript goes to the summary plan. The
`Compacted` event and shell `CompactionDto`
gain `pruned_count` (serde-defaulted), so a
prune-only turn reports removed 0 / pruned N
in the CLI line, the JSON event, the result
aggregate and the UI divider; the shell
persists the pruned transcript wholesale,
exactly as a summarized one. `AppConfig`
carries `compaction` raw (import preserves
it; inspection/`config get` show usable
fields + other key names; wholesale
set/unset refuses); doctor and the dry-run
preview name the effective fields.

## Live merged snapshots config (round 234)

`merged_config::parse_snapshots_layer`
validates each trusted layer's `snapshots`
(current spelling) / `snapshot` (v1) into
`MergedConfig::snapshots`
(`snapshots::SnapshotSettings`, enabled +
source): global, then `OPENCODE_CONFIG`,
then user `config.json`, later layer wins;
within a layer a usable native V2 `snapshots`
beats v1 `snapshot` (round 296, warning when
they disagree; this reverses round 234's
v1-wins reading),
and an unusable value warns by key only —
never echoed — contributing nothing, so a
typo leaves capture on. A project value is
ignored with a warning in
`warn_project_keys` — switching off undo is
the user's call, not a checkout's. CLI and
shell turn runners call
`ToolRegistry::without_snapshot_capture`
when `snapshots.capture()` is false: the
registry's `ToolContext` drops the store
and sets `snapshots_disabled`, so
`write_file`/`edit_file` skip capture and
their results say the edit cannot be
undone, while the caller's store keeps
earlier snapshots undoable under the usual
divergence/root guards. `AppConfig` carries
both spellings raw (import preserves them;
inspection/`config get` show boolean or
`"invalid"`; `config set` stores either
boolean explicitly, since absent means on
and a stored `true` overrides a trusted
`false`); doctor and the dry-run preview
name the effective value and source.

## Live merged tool_output config (round 235)

`merged_config::parse_tool_output_layer`
validates each layer's `tool_output` object
(`max_lines` 1–100,000, `max_bytes`
1–4,194,304; unknown/wrong-typed fields warn
by name only) into
`MergedConfig::tool_output`
(`tools::ToolOutputSettings`, per-field
value + source; `None` = OpenCode's
2,000-line / 51,200-byte defaults). Trusted
layers apply global → `OPENCODE_CONFIG` →
user, field-for-field. Project layers go
through `tighten_tool_output`: a field
applies only when it lowers the effective
limit, raising warns and is ignored.
CLI/shell turn runners install it with
`ToolRegistry::with_tool_output`;
`ToolRegistry::execute` then applies one
global cut to every tool result (success or
error; `bash` tail, others head; a result
already carrying the truncation note passes
through), built-in tools and the MCP
adapter apply the same settings from
`ToolContext`, and subagent children inherit
the parent's. The full output is never
written to disk (deviation from OpenCode's
truncation directory — tool output can
carry secrets). `AppConfig` carries the
object raw (import preserves it;
inspection/`config get` show usable fields
+ other key names; wholesale set/unset
refuses); doctor and the dry-run preview
name the effective limits and sources.

## Live merged shell config (round 236)

`merged_config::parse_shell_layer` validates
each layer's `shell` value through
`shell_escape::validate_shell` (a short name
or absolute path naming a shell in
`KNOWN_SHELLS`; relative paths, embedded
arguments, `{env:…}`/`{file:…}` references
and unknown shells warn by key only) into
`MergedConfig::shell`
(`shell_escape::ShellSettings`, value +
source; `None` = platform default). Trusted
layers apply global → `OPENCODE_CONFIG` →
user, later wins; a project value warns and
is ignored (a shell value is a command to
spawn). `shell_escape::shell_command` builds
the one-shot invocation (`cmd /C`,
`pwsh`/`powershell -Command`, the rest
`-c`; absent/unvalidated = `sh -c` /
`cmd /C`, the pre-236 behaviour) for the
`bash` tool (`ToolRegistry::with_shell`,
installed per turn by CLI/shell),
`run_shell_escape_with_shell` (`!shell` /
`boc run`), and new desktop terminal tabs
spawn the configured shell interactively
(absent keeps `$SHELL` / `%COMSPEC%`).
Lifecycle hooks and formatter entries keep
their own command form/argv. `AppConfig`
carries the value raw (import preserves it;
inspection/`config get` show a usable shell
or `"invalid"`; `config set shell`
validates); doctor and the dry-run preview
name the effective shell and source.

## Live merged top-level tools config (round 237)

`merged_config::parse_tools_layer` validates
each layer's top-level `tools` map through
`agents::parse_tools_json` (the agent
`tools:` alias/glob rules: `write` →
`write_file`, `grep`/`glob`/`list` → `search`,
MCP globs over `mcp__<server>__<tool>`;
unknown keys, non-boolean values and
`external_directory`/`doom_loop` warn by name
only) into `MergedConfig::tools`
(`agents::GlobalToolSettings`, ordered
entries with sources; last matching entry
wins). Layers apply global →
`OPENCODE_CONFIG` → user → project
(`.opencode` then root); a project entry may
only disable — a project `true` warns and is
dropped at discovery, so a checkout cannot
re-enable a tool the user switched off.
CLI/shell turn runners remove
`tools.effective_disabled(name, agent)` tools
from the registry after MCP registration
(absent, not gated); the CLI also skips MCP
connect when every MCP tool is disabled,
refuses a `--tools` allowlist naming a
disabled tool, and refuses `@agent` mentions
when `task` is effectively disabled (desktop
mentions likewise). A user/global agent's
`tools: true` re-enables for its primary
turn (`GlobalToolSettings::effective_disabled`);
a project agent's never does, and subagent
children use the global form only
(`TaskTool::with_global_tools` plus the
callers' child allowlists), so delegation
never widens the surface. `AppConfig`
carries the object raw (import preserves it;
inspection/`config get` show usable
normalized entries; wholesale set/unset
refuses); doctor, the dry-run preview and
Settings name the entries and sources.

## Live merged watcher.ignore config (round 238)

`merged_config::parse_watcher_layer`
validates each layer's `watcher` object
through `tools::parse_watcher_value`
(project-relative globs only; absolute/`~/`/
drive/`..` patterns, `{env:…}`/`{file:…}`
references and `!` negation warn by key
only and drop; other `watcher.*` keys warn
by name) into `MergedConfig::watcher`
(`tools::WatcherSettings`, ordered entries
with sources, deduped and capped at 256).
Layers union global → `OPENCODE_CONFIG` →
user → project (`.opencode` then root):
ignoring more is tighten-only, so a project
layer may add patterns and no layer removes
another's. CLI/shell turn runners install
it with `ToolRegistry::with_watcher`; the
`search` walk prunes matching dirs/files
regardless of `respect_gitignore`, subagent
children inherit the parent's patterns, and
the desktop `@` list uses
`mentions::list_project_files_with_watcher`.
There is no file watcher — the patterns
govern discovery walks only, and explicit
`read_file`/`@file` access is never blocked.
`AppConfig` carries the object raw (import
preserves it; inspection/`config get` show
usable patterns; wholesale set/unset
refuses); doctor, the dry-run preview and
Settings name the entries and sources.

## Live merged update/autoupdate config (round 239)

`update::parse_update_values` validates each
layer's `update` (`disable`/`notify`/`auto`)
and legacy `autoupdate` (`true`/`false`/
`"notify"`; a usable `update` wins within a
layer, invalid values warn by key only) into
`MergedConfig::update` (`update::UpdateSettings`,
mode + source; absent = OpenCode's default
`notify`). Trusted layers merge global →
`OPENCODE_CONFIG` → user, later wins; project
values are ignored + warned in
`warn_project_keys` (OpenCode ignores
project-level `update` too). `boc update` and
the shell's `check_for_updates` pass the
settings to
`update::check_for_updates_with_settings`:
`disable` returns `UpdateStatus::Disabled`
before endpoint validation or any network,
`auto` runs the check and appends the
no-install note (`can_install` stays `false`;
installation needs the parked signing/release
channel). `AppConfig` carries both keys raw
(import preserves them; inspection/`config
get` show the usable mode or `"invalid"`;
`config set` validates both spellings);
doctor, the dry-run preview and Settings name
the mode and source.

## Live merged policies config (round 240)

`policies::parse_policy_values` validates each
layer's `policies` and legacy
`experimental.policies` (legacy first) into
ordered binary statements; legacy
`integration.use` `mcp:`/`skill:` resources
convert to `mcp.use`/`skill.use`, known but
unapplied actions (`integration.*`,
`plugin.use`, `experimental.server.pair`)
warn by name and drop, invalid statements
warn by action/key only — resource patterns
are never echoed. `MergedConfig::policies`
assembles project `.opencode`, project root,
global, `OPENCODE_CONFIG`, user — reverse of
ordinary precedence, so broader configuration
evaluates last and overrides narrower
(last match wins; an `allow` only lifts an
earlier `deny`). The effective set installs
into `AppConfig::effective_policies`
(serde-skipped, never persisted).
`provider.use` denies through
`provider_disabled_reason`; `tool.use` and
`websearch.use` hard-deny inside
`PermissionGate::check` after rules/overlays
(never prompts, beats `--yes`, carried into
subagent children and `@agent` mentions,
stripped from the desktop gate between
turns); `mcp.use` filters the merged
installed list and refuses catalog
install/connect and live desktop tool
registration; `skill.use` filters the turn
catalog/index. Doctor, the dry-run preview,
`boc permissions list|check` and Settings
name counts by action/effect/source only.

## Doom-loop permission guard (round 241)

`agent::DoomLoopTracker` counts consecutive
identical tool calls within one run (name +
canonical arguments JSON; a different call
resets). At `DOOM_LOOP_THRESHOLD` (3) and on
every further identical repeat,
`approve_call_guarded` first gates a synthetic
`doom_loop` call (arguments: description naming
the repeated tool and count, the tool name, and
its input) through the run's ordinary approval
authority — legacy sync hook or streaming
`ToolPermissionGate` — then gates the real call
as before. Sequential calls and parallel `task`
runs (issued order) share the tracker; plan-mode
refusals return before the gate and do not
count. Because the synthetic call is ordinary,
persisted rules (built-in default
`doom_loop: ask` in `permissions::default_rules`;
older files ask via the no-match fallback),
config/agent permission overlays (scalar
`doom_loop` in `agents::normalize_permission_key`;
pattern maps are non-granular — `"*"` is the
scalar, other patterns warn un-echoed) and
`tool.use` policies all decide it with their
existing trust shapes: may-loosen layers can
permit repeats, project tighten-only allows
cannot, any deny sticks and beats `--yes`,
`ask` prompts (answered by `--yes`/
`--deny-asks`; always answers persist for
`doom_loop` only). Subagent children run under
the rules-only gate, so a repeat refuses there
unless a may-loosen layer allows it.
`external_directory` remains unapplied: file
tools are confined to the project root in
`tools::ToolContext::resolve`, and honouring an
`allow` would be a sandbox change, not a
permission-key change.

## Command agent/subtask resolution (round 242)

`commands::CustomCommand`/`ExpandedCommand` carry
the tri-state `subtask` (`subagent` spelling wins
in both parsers, frontmatter order aside).
`agents::resolve_command_agent` is the one
resolution rule both shells share: `Keep` (no
agent/mode/subtask), `Primary(Option<CustomAgent>)`
(primary/all agent, `subtask: false`, or a mode's
built-in override — `None` clears a previously
selected custom agent so its prompt/permissions
cannot leak across a mode switch), or
`Child(AgentMention)` (subagent agent, or
`subtask: true` with any agent or none — generic
`task`/mode override when unnamed). Unknown or
disabled command agents refuse by name; hidden
agents resolve (explicit naming). The shells apply
it after command expansion and before storage:
a primary swap recomputes sampling from the
pre-agent base, reverts provider/model to the
pre-agent-model state, recomputes steps from the
explicit flag, and swaps the `agent:<name>`
system-prompt section, then applies model
precedence command > command agent > selected
(CLI: only under `--default`; explicit preset and
explicit `--agent` win). A child is injected at
the head of the `@agent` mention plan, so the
existing validation (primary/global `tools`
task-disable, persisted/overlay/policy `task`
deny, prompt cap), read-only child registry,
overlay layering and report section apply
unchanged; it is synchronous and the primary
still answers — not a background child session.

## glob tool (round 344)

`GlobTool` in `crates/core/src/tools.rs` is a
read-only built-in beside `search`, registered in
every built-in registry (plan mode and subagent
children included). Arguments follow OpenCode's
documented shape: `pattern` (required; no `/`
matches the basename at any depth, `*`/`?` within a
segment, `**` across segments), optional `path`
subdirectory (matched relative to it, reported
project-relative), `hidden` (default false), and
`limit` (default 100, clamped 1–1000, truncation
noted). The walk reuses the search sandbox rules:
symlinks never followed, `.git`/build dirs always
skipped, root `.gitignore` + `watcher.ignore`
honoured, 50,000-match cap, deterministic path
order (not OpenCode's mtime order; no ripgrep, no
brace expansion — stated in the tool description).
The permission gate maps `glob` to the existing
`search` gate (detail = pattern), and each
search-family `tools:` key (`search`/`grep`/
`glob`/`list`) names all three tools, since each
aliased `search` before `glob`/`grep` existed —
disabling any disables all three, never loosening
a config.

## grep tool (round 345)

`GrepTool` in `crates/core/src/tools.rs` is OpenCode's
regex content search beside literal `search` and
`glob`, in every built-in registry (plan mode and
subagent children included). Arguments follow
OpenCode's documented shape: `pattern` (required,
regex unless `literal: true`), optional `path`
file/subdirectory, `include` file glob (filters even
a named file), `caseSensitive` (default true), and
`limit` (default 100 matching lines, clamped
1–1000, truncation noted). The engine is the `regex`
crate — already in Cargo.lock transitively, now a
direct dependency with no new packages — which
matches in linear time, so catastrophic patterns
cannot hang a turn; the pattern is capped at 1,000
chars and the compiled program at 1 MiB, and
lookaround/backreferences refuse by name without
echoing the pattern. The walk is shared with
`search` (`collect_search_files`): symlinks never
followed, `.git`/build dirs always skipped, root
`.gitignore` + `watcher.ignore` honoured, 50,000-file
cap, binary/oversized files skipped, deterministic
path/line order (no ripgrep, no 30-second timeout);
`search` keeps its explicit-file glob bypass
byte-identically. The permission gate maps `grep`
to the existing `search` gate and the search
family's detail is the pattern first, never the
path, matching OpenCode's documented resource.

## read_file directory listing (round 346)

`ReadFileTool` in `crates/core/src/tools.rs`
follows OpenCode's `read`: a directory `path`
(`.` = project root, `filePath`/`file_path`
aliases) returns a non-recursive listing
instead of an error — header with the
project-relative directory and entry count,
entries one per line, `/` for directories,
`@` for symlinks (targets never disclosed or
followed), case-insensitive order, hidden/
gitignored/build entries included (explicit
read, not discovery; the `@dir` mention
listing keeps its own cap/skips), control
characters in names escaped, `offset`/`limit`
paging entries (0-based, default page at
most 2,000 and within `tool_output`,
50,000-entry scan cap refusing with the true
count). The sandbox and `read` permission
gate (path as resource, alias included) are
unchanged, and regular-file reads are
byte-identical. Numbered file pages followed
in round 347 (below); no image/PDF
pass-through, no instruction-file reminder;
junk paging types refuse by name.

## read_file numbered file page (round 347)

An explicitly paged regular-file read (either
`offset` or `limit` present) returns OpenCode's
numbered page instead of the previous bare
slice: header with the project-relative file
and line count, 1-based `N: ` prefixes (the
tool description states they are not part of
the file), at most 2,000 lines / 50 KiB per
page and never past `tool_output` — header and
note count inside `tool_output`, so the default
page carries 1,998 numbered lines, a smaller
`tool_output` wins and a larger one does not
widen the page — lines shortened after 2,000
characters with a marker, a byte-capped page
still advancing by one shortened line, and a
showing/continue note (empty, past-the-end and
`limit: 0` stated). A read with neither
argument stays the exact whole-file content,
byte-identical, so `edit_file`/`apply_patch`
exact text never carries prefixes — the stated
deviation from OpenCode numbering every text
read; the paged view is display only (CRLF and
final-newline shape not preserved). `offset`
stays 0-based; no image/PDF pass-through.

## bash workdir/timeout/description (round 349)

`BashTool` in `crates/core/src/tools.rs`
accepts OpenCode's `shell`/`bash` argument
shape — optional `description`, `workdir`
(`cwd` alias) and `timeout` in milliseconds
beside the existing `timeout_secs` — instead
of silently ignoring all three.
`bash_workdir` resolves the directory
through the `ToolContext` sandbox (relative
or absolute-inside-root, existing directory
only; escapes refuse) and `bash_timeout`
requires the two timeout spellings to agree
exactly when both are given. Conflicting
spellings, non-string labels/directories and
junk/zero/negative/fractional timeouts
(including a junk `timeout_secs`, formerly a
silent default) refuse by argument name,
values never echoed; `background: true`
refuses rather than silently running in the
foreground. The 30s default and 300s cap are
unchanged (OpenCode's 120s default and
background runs are not adopted), whole-second
timeout messages stay byte-identical, and the
permission gate still names the command as
its resource (`agent::tool_detail`), never
the description or workdir. The workdir only
confines where the command starts; the
command itself remains unsandboxed behind
the approval gate.

## edit_file replaceAll (round 348)

`EditFileTool` in `crates/core/src/tools.rs`
accepts OpenCode's `edit` argument shape —
`filePath`/`oldString`/`newString` beside
`path`/`old_text`/`new_text`, plus
`replaceAll`/`replace_all` (default false) —
and `WriteFileTool` accepts `filePath`.
Without `replaceAll` the old text must occur
exactly once and the success output is
byte-identical to before; with it every exact
occurrence is replaced in the same single
snapshot/formatter pass and the count is
reported. Old and new text must differ (a
no-op edit refuses, OpenCode's rule).
`req_str_no_conflict` guards the mutating
tools: two spellings of one argument with
different values, a non-string spelling, or a
non-boolean/conflicting `replaceAll` refuse
by argument name, values never echoed. The
sandbox and the `edit` permission gate are
unchanged (`agent::tool_detail` already names
`filePath` as the path resource, never the
old/new text). Exact matching only — no fuzzy
replacer strategies — and no read-first
prerequisite is enforced.

## apply_patch tool (round 243)

`crates/core/src/patch.rs` is a built-in registry
tool beside `write_file`/`edit_file`. Parsing is
strict (envelope, section headers, `+`-only Add
bodies, `@@` hunks, caps 1 MB / 64 files / 20,000
lines, no path named twice) and errors name line
numbers, never patch content. Planning resolves
every path through the `ToolContext` sandbox,
reads before-contents, and computes after-contents
in memory (exact sequential hunk matching, `@@`
locator = exact line, `*** End of File` = EOF
anchor, CRLF/final-newline preserved) — any
failure refuses the whole patch before a write.
Applying writes/deletes per file with the same
two-phase undo snapshot and formatter step as
write/edit; a mid-apply failure rolls earlier
files back to their before-contents (best effort,
reported). The permission gate maps the tool to
`edit`; `agent::tool_detail` and the shell's diff
capture use `patch::patch_paths` (header paths
only, never the body), the shell keeping a
per-file pending-diff list for one call. Not
read-only: plan/subagent registries exclude it.
`tools:` normalization maps `apply_patch` to
itself and legacy `patch` to both `edit_file` and
`apply_patch` (tighten-only migration).

## Models.dev catalog browsing (round 267)

`crates/core/src/catalog.rs` is a read-only discovery
surface behind `boc models --catalog`: it fetches
`https://models.dev/api.json` only on that explicit
flag (20s timeout, capped redirects, 16 MiB streaming
body cap, no key/config/cookies), parses the
provider-keyed document defensively (provider/model
caps, control characters stripped, `api`/`doc` kept
only as credential-free https with query/fragment
removed, `env` kept only as valid env-var names,
wrong-typed fields absent), and filters by exact
provider / case-insensitive search / catalog-priced
$0. It creates nothing: chat still resolves providers
through presets + user/trusted config, so a catalog
endpoint cannot receive content or a key until the
user configures that provider. The CLI marks
configured/disabled providers from local config;
round 268 adds the desktop surface below. Round 365:
the local listing gains `boc models --verbose`
(per-model pricing/capability line in text, unknown
named unknown; JSON `verbose: true` only when asked),
and OpenCode's `--refresh` refuses by name — there is
no on-disk models cache here to refresh, so the
explicit `--catalog` browse above is the only fetch.

Round 366 adds `boc debug paths [name]` over core
`paths::debug_paths`: the labelled home/config/data/
db/tmp locations this app really uses, or one
selector alone for scripts, read-only (nothing
created, moved or opened; a legacy-only sessions
database is reported at the data-dir file with
`db_state`, never migrated by asking). OpenCode's
cache/state/bin/log/repos selectors refuse by name
— no such trees exist here — and `heap-dump`
refuses with the no-server reason. Round 367 adds
`boc debug config [project-folder]` (the resolved
configuration: native inspection plus the
labels-only merged summary with sources, secrets
redacted, unparseable native config reported with
`merged_config: null` and exit 1) and `boc debug
agent <name>` / `boc debug agents`, which forward
to the tested `boc agents show`/`list` surfaces so
the loaded-agent view cannot drift from them;
`--tool`/`--params` manual tool execution and the
info/skill/scrap/file/rg/lsp/snapshot/startup forms
refuse by name with their real route. CLI-only,
read-only.

## Desktop Models.dev catalog (round 268)

The desktop modal is a thin surface over the same
core catalog: `browse_models_catalog` in the shell
runs only when the UI's explicit Fetch button
invokes it (opening the modal, typing a search,
ticking $0-only, `/catalog` and the palette fetch
nothing), validates the query in core
(`validate_catalog_query`) before any network,
fetches key-free via `fetch_catalog`, and returns
core's bounded `CatalogView` (`catalog_view`: 200
models shown, truncation named, provider index
until a search/$0-only expands models) marked
configured/disabled against the merged config.
Nothing is installed or auto-configured; chat still
resolves through presets + user/trusted config, so
a catalog endpoint cannot receive content or a key
until the user configures that provider. Remote
strings render escaped in the UI; DEMO serves a
mock catalog through the same view rules and
contacts nothing. Tauri shell uncompiled on this
VM (webkit2gtk/gtk) — core view cargo-tested.

## Hidden system agents (round 269)

`title`/`compaction`/`summary` are hidden
built-ins in core `agents` (forced hidden,
refused as primary/subagent/command/default).
Job resolution lives in core `small_model`:
`discover_small_model` reads each trusted layer
once (global < `OPENCODE_CONFIG` < user;
project read only to warn) and extracts
`small_model` plus `agent`/`agents`
`title`/`compaction` model/prompt/disable;
`resolve_job_model` applies agent > small_model
> caller fallback, disabled short-circuits.
CLI and shell build separate title/compaction
providers per turn; the agent loop takes the
compaction provider/prompt/disabled flag.
Prompt text never enters DTOs or dry-run
reports (presence only). Tauri shell
uncompiled on this VM (webkit2gtk/gtk).

## Session summary job (round 270)

`agents.summary` resolves through the same core
`small_model` discovery as title/compaction
(`SystemJobKind::Summary`, trusted layers only,
agent > `small_model`, disabled short-circuits),
but no turn runs it: `boc sessions summarize`
and the shell's `summarize_session` (`/summarize`)
are the only callers, and both refuse when
neither model is configured instead of falling
back to a turn model. Core builds the bounded
transcript excerpt (`session_summary_input`:
head+tail, system/reasoning excluded, tool
arguments never sent) and sanitizes/caps the
reply; the result is stored in the
`session_summaries` table (point-in-time message
count for staleness, cascade on session delete)
and read back by `--show` / `/summarize show` /
`sessions show` with no model contact. Tauri
shell uncompiled on this VM (webkit2gtk/gtk).

## Summaries in export/backup/fork (round 271)

Core `export` renders the stored summary
(`session_summaries` row) into both export
formats and validates it back on import
(cap/sanitize/provenance; display-only, never
model input); `import_session` restores it via
`SessionStore::restore_session_summary`
(original timestamp preserved), backup
manifest/verify/restore count it, and
`SessionStore::fork` copies the row in the
same transaction on a full fork only.
Exact-duplicate matching and dedupe
keeper/delete rules treat the summary as
metadata a copy may carry that a keeper does
not. The shell only adds `has_summary` to the
export result; the UI fallback fetches
`summarize_session` show-only. Tauri shell
uncompiled on this VM (webkit2gtk/gtk).

## System-agent job usage (round 272)

Plain (non-streaming) provider replies keep
their `usage` object
(`parse_chat_response_with_usage` →
`OpenAiClient::chat_with_usage` →
`ChatProvider::chat_plain_with_usage`, default
no usage). `usage_events` gained a `kind`
column (`turn`/`title`/`compaction`/`summary`,
migrated in place; legacy NULL reads as `turn`,
unknown kinds refused on record). Compaction
inside a run emits `AgentEvent::JobUsage`
(labelled small provider via
`with_small_provider_label`, unlabelled = turn
fallback; failed/empty attempts record too);
title/summary callers record from the
`generate_*_with_usage` results. Pricing is
the existing known-pricing-only resolution;
`boc usage`/panel aggregate `by_kind`. Tauri
shell uncompiled on this VM (webkit2gtk/gtk).

## Child-session search (round 274)

**Child-session content in cross-session search** (rows 3/14 improve; counts unchanged **16 present / 24 partial / 4 missing**): round 246 stored every subagent run as a child session but left its content unsearchable — finding what a child actually said meant opening the parent and each child by hand. Now core `SessionStore::search` scans children beside top-level sessions (`list_all`, same title/project/message/tool-call text, stored system messages still excluded in children exactly as at top level) and every child hit carries `parent_session_id`/`parent_title`/`agent_name` (`SessionSearchHit::is_child`; older payloads without the fields read as top-level), so a child hit is never mistaken for a top-level session. The boundaries are stated and tested: children still stay out of the top-level list/stats/bulk surfaces, terms are ANDed within one session only (a parent term plus a child term matches neither), the parent's title is not part of the child's searchable title text (the agent name is), and an archived child is found flagged both ways. Surfaces: `boc sessions search` text labels `[subagent child · @<agent> · parent: <title>]` (pinned/archived combine, never hide it), `--json` adds the linkage fields (null at top level) with `state: "child"`, help states it; desktop search hits show `subagent child · @<agent> · parent “<title>”` in the meta line, `/search` status/toast and Settings help state the scope, and opening a child hit seeds `knownChildSessions` from the hit first — without that, a child whose parent was never opened would resolve as no session, hiding the child bar and the inspect-only send guard; the shell's real sibling list then replaces the seed. DEMO search mirrors core over the mock children (labelled, persists nothing). Honest limits: children are still inspect/fork only (no continue-in-place or background runs), child usage still records on the parent session as kind `subagent` (round 273; child-session `boc usage <child>` shows none of it), a named agent's `model:` still does not apply to its child, summary generation remains explicit-only, no catalog variant resolution, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 273 exactly (Cargo 733: 728 unit + 5 E2E; UI 1514/1514; DEMO check-ui 3346 executed checks; parity 16/24/4). Tests: Cargo 735 (730 unit: 113 CLI + 617 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1518/1518, DEMO check-ui 3348 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/list-search-json.png` (real CLI output against a fixture DB, regenerated and inspected; child text label, `state: "child"` and parent linkage in JSON visible, top-level list omitting the child). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Subagent-child usage kind (round 273)

`subagent` joins `USAGE_KINDS` between `turn`
and the job kinds. The task-tool event sinks in
CLI and shell collect child `AgentEvent::Usage`
into a separate vec from primary steps (one sink
serves delegation, `@mention` and command
subtasks) and record against the parent session
with the turn preset/model — the provider/model
children actually run on, since an agent's
`model:` is not applied to its child — priced by
the same known-pricing-only resolution. Parent
totals therefore still include delegation spend;
`by_kind` separates it. Child sessions carry no
usage rows of their own. Tauri shell uncompiled
on this VM (webkit2gtk/gtk).

## Child-session usage attribution (round 275)

**Child-session usage attribution without double-counting** (rows 3/40 improve; counts unchanged **16 present / 24 partial / 4 missing**): rounds 273/274 left child spend visible only on the parent — `boc usage <child>` showed none of it, so what one delegation cost meant opening the parent and guessing its share. The accounting rule is now explicit: the parent session stays the accounting owner (`session_id`, kind `subagent`, so a turn's cost still includes its delegations) and each record additionally names the stored child session that ran the step (`child_session_id`, migrated in place; pre-275 rows and runs whose child was not stored stay unattributed — which child ran them is not guessed). Library/all, by-model, by-kind and recent totals count every record exactly once; the parent scope is unchanged; the child scope shows the attributed subset, so parent and child scopes overlap by design and must never be added together (every surface that shows a child scope says so). Attribution is validated in core (`record_usage_attributed`: subagent kind only, child must exist as a child of the owner, refusals store nothing) and threaded from the task tool (`SubagentEvent.child_session_id`, so parallel children attribute to themselves) through the CLI and desktop sinks; if attribution is refused at record time (child deleted mid-turn) the billed spend still lands on the parent unattributed with a note, never dropped. Deleting a child alone clears the attribution and keeps the parent's record; deleting the parent cascades both; session detail agrees with the usage scopes. Surfaces: `boc usage <child>` text labels the subset rule, `--json` recent rows carry `child_session_id` (null when unattributed), recent text names the child, `sessions show`/`delete` state the parent-owned rule, help states it; desktop usage panel notes the subset rule on a child session and labels attributed recent rows, DEMO mirrors the child scope over the mock children (labelled, persists nothing). Honest limits: children are still inspect/fork only (no continue-in-place or background runs), pre-275 child steps cannot be retro-attributed, a named agent's `model:` still does not apply to its child, summary generation remains explicit-only, no catalog variant resolution, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 274 exactly (Cargo 735: 730 unit + 5 E2E; UI 1518/1518; DEMO check-ui 3348 executed checks; parity 16/24/4). Tests: Cargo 738 (733 unit: 113 CLI + 620 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1521/1521, DEMO check-ui 3349 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/usage-json.png` (real CLI output against a fixture DB, regenerated and inspected; child-scope subset line, recent-row child attribution and `child_session_id` in JSON visible, library still 7 calls). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Named agent model on its child (round 276)

**Named agent `model:` applied to its subagent child** (rows 2/3/40 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official agents guide (page text, crawled 2026-12-18) — a subagent uses its configured model, or inherits the parent session's model when none is configured — but here a named agent's `model:` was reported not applied and every child ran on the turn model. Now core `plan_child_model` resolves it against the merged config (trusted providers only): a user/global agent's model applies to its child (task delegation, `@mention` and command subtask alike, built-in overrides included), while a project agent's model never redirects the child — project definitions tighten only, so a checkout cannot move a child's prompt/project context or billing to another provider whether the parent model delegated or the user mentioned it by name; it inherits the turn model and the report header names why. Malformed references (value never echoed), unknown providers, disabled/allowlist/`provider.use`-denied providers and unsafe/missing endpoints likewise inherit with the reason named — no provider is ever guessed, and a disabled agent still refuses before any of this. CLI and desktop build the applied child provider with the user's own key (env → keyring → literal config in the CLI; Settings/keyring/env/config in the shell; value never shown), turn sampling guarded for the applied preset (Experiential Labs: minimal/medium turn sampling falls back to the turn model with the reason named, `parallel_tool_calls` stripped and named, low/high/max only — guards unchanged); a missing key for a keyed provider also falls back, named. The delegating model sees the applied `provider/model` (or inherits) in the task tool description, the child report header states which model ran in success and failure alike, the desktop child card names it live, mention/command warnings and `boc chat --dry-run` (text + JSON `model_applied`/`model_provider`/`model_id`/`model_note`, preview reads no key and contacts nothing) state the plan, and `SubagentEvent` carries the actual provider/model so usage records against the model that really ran, priced from that preset's known models (parent stays accounting owner, child attribution unchanged). Honest limits: children are still inspect/fork only, the agent's temperature/top_p/variant/options still do not apply to the child (turn sampling rides along, named in the header when set), no catalog variant resolution, summary generation remains explicit-only, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 275 exactly (Cargo 738: 733 unit + 5 E2E; UI 1521/1521; DEMO check-ui 3349 executed checks; parity 16/24/4; no recurrence of round 275's transient core-test failure). Tests: Cargo 741 (736 unit: 113 CLI + 623 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1525/1525, DEMO check-ui 3352 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/child-model.png` (real CLI dry-run output against a fixture, regenerated and inspected; user agent model applied, project agent model inheriting with reason, JSON plan fields visible). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Named agent sampling on its child (round 277)

**Named agent sampling applied to its subagent child** (rows 2/3/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official agents guide (page text, crawled 2026-12-18) — `temperature`/`top_p` are per-agent model configuration and extra agent options pass through as model options — but here a named agent's temperature/top_p/variant/options were reported not applied to its child and turn sampling rode along. Now core `plan_child_sampling` resolves the child's sampling field-by-field: an explicit turn choice (CLI flag / desktop Reasoning picker) always wins, the child agent beats standing config and the primary agent's fields (top-level temperature/top_p over `options:`, `options.reasoningEffort` over a reasoning-level `variant`), and the child provider — inherited turn provider or an applied agent model (round 276) — is resampled with the result (`ChatProvider::with_sampling_params`; `OpenAiProvider` clones the same endpoint/model/key/headers/retries, Experiential wire-safety net re-applied; a provider that cannot be resampled, or no turn sampling attached, runs on turn sampling and the header says so). Safety shape: a project agent tightens only on spend/behaviour fields — `max_output_tokens`, reasoning level and verbosity apply only at or below the turn's, `parallel_tool_calls` only `false`, `tool_choice` only `none` — so a checkout cannot make a delegated child bill more or force tool calls, while temperature/top_p/top_k/min_p/penalties/seed/stop/response-format apply as written; a user/global agent's fields apply whole, like its `model:`. Experiential Labs guards unchanged and now field-scoped: an agent `minimal`/`medium` level (or variant) is not applied and the turn value stands, `parallel_tool_calls` is stripped whoever set it, low/high/max only, never mapped; a valid agent level overriding a turn-config `minimal` lets an applied Experiential model run instead of falling back, while turn-set sampling the preset refuses still falls back to the turn model named. Surfaces: `[child sampling: …]` header line in success and failure reports (task delegation, `@mention` and command subtask alike, built-in overrides included), mention/command warnings, `boc chat --dry-run` text + JSON `sampling_applied`/`sampling_kept_turn`/`sampling_not_applied`/`sampling_stripped`/`sampling_note` (preview reads no key, contacts nothing), and the DEMO tasks card labelled; field names only — stop-sequence text and other values are never echoed. Honest limits: children are still inspect/fork only, summary generation remains explicit-only, no catalog variant resolution (a non-reasoning variant is named not applied), shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 276 exactly (Cargo 741: 736 unit + 5 E2E; UI 1525/1525; DEMO check-ui 3352 executed checks; parity 16/24/4). Tests: Cargo 743 (738 unit: 113 CLI + 625 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1530/1530, DEMO check-ui 3353 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/child-sampling.png` (real CLI dry-run output against a fixture, regenerated and inspected; explicit flag kept, user agent fields applied, project tighten-only refusals and JSON plan fields visible). Tauri shell uncompiled on this VM (webkit2gtk/gtk).


## Declared model variants (round 278)

`crates/core/src/variants.rs` parses model variants declared in
trusted/user config only — v1 `provider.<id>.models.<model>.variants`
(object keyed by name), v2 `providers.<id>.models.<model>.variants`
(array of `{id, settings, headers, body}`), and
`capabilities.reasoning.effort` (explicit declarations win,
`default` adds none; `toggle`/`budget` warn by name as not applied —
no verified wire mapping). Overlays pass the agent-option allowlist
only; header/body passthrough and reserved/unknown fields warn by
name, values never echoed. Project provider definitions never reach
the parser (ignored + warned in merged config), so a checkout cannot
declare a variant; trusted layers merge per model/variant (higher
layer replaces or disables). Resolution is exact provider/model/name
against the model the agent actually runs on, primary and child
alike, with precedence explicit flag/UI picker > agent fields >
declared variant > standing config; a declared/disabled variant
suppresses the reasoning-level reading of its name, and a project
agent's variant fields tighten only on spend/behaviour fields for
its child. Models.dev `reasoning_options` parse defensively in
`catalog.rs` for display in explicit catalog browsing only — fetched
catalog data is never applied to a turn. Experiential Labs guards
(low/high/max, no `parallel_tool_calls`) re-run after variant
application in CLI and shell.

## LSP config (round 279)

`crates/core/src/lsp.rs` owns `LspSettings` /
`parse_lsp_value`: one layer's `lsp` value (`true` /
`false` / per-server object) validated strictly,
warnings naming server/field only. Trusted layers
(global / `OPENCODE_CONFIG`) merge field-for-field
under user config in `merged_config`; project layers
parse tighten-only (`false` / `disabled: true` only —
enable/command/env/initialization drop with warnings)
and apply last, so a checkout can restrict but never
choose a command to spawn. `ToolRegistry::with_lsp`
re-registers `lsp_diagnostics` carrying the settings
or drops it when every server is disabled;
`ToolContext.lsp` carries them into a full-access
General child via `inherit_context`. A configured
launch (`LspLaunch`: binary, args, env,
initialization) is part of the pool key fingerprint,
so changing config respawns rather than reusing a
server launched the old way; initialization options
merge over the built-in defaults top-level key by
key. Summaries (`LspSettings::summary`) carry ids,
flags, sources, env names and presence only.
Deviation stated in docs/UI: omitted `lsp` does not
disable the on-demand permission-gated tool.

## LSP tool operations (round 280)

`LspTool` (`lsp`) shares `LspDiagnosticsTool`'s
launch resolution, pool and merged `LspSettings`:
`LspPool::query` / `PooledServer::query` initialize
(with definition/references/hover/documentSymbol/
workspace-symbol capabilities), sync the target
document, then await the matching JSON-RPC response
while applying notifications and refusing
`workspace/applyEdit` as before; dead-server
evict/respawn-once and stderr-tail errors match
diagnostics. Parsing is confined in core
(`parse_locations` / `parse_symbols` /
`parse_hover`): project-relative paths only,
outside-root (incl. symlink) results counted and
omitted, server text control-stripped and capped.
The tool is not read-only, defaults to ask, is
dropped with diagnostics when config disables every
server, and rides `inherit_context` into the
General child; `permission`/`tools` key `lsp`
expands to both tools at parse time.

## Custom LSP servers (round 281)

`LspServerDef` (id, optional built-in, normalized
extensions) generalizes the pool key, pooled server,
reports and selection: `LspSettings::defs()` yields
built-ins (trusted `extensions` remap applied) then
custom servers from trusted/user layers only.
A custom entry is usable only with both `command`
and `extensions` (judged after layer merging);
incomplete entries stay nameable for refusals and
summaries (`custom`/`usable`/`extensions`, presence
only) but never spawn. Project layers reach the
parser untrusted: only `disabled: true` survives,
including disabling a custom server by name.
`select_def` picks forced id, else first enabled
server handling the extension (built-ins first),
else names a disabled/incomplete claimant.
Project scans (`detect_project_servers`) keep
marker detection for built-ins and add usable
custom servers with files present. `languageId`
for custom files comes from a known-extension
table, else the server id; initialization options
for custom servers are exactly the configured
object (no built-in defaults). CLI `--language`
takes any server id; JSON/listing include custom
entries without echoing the command.

## Built-in LSP catalog (rounds 283, 308)

`BUILTIN_DEFS` in `crates/core/src/lsp.rs` is the
single table behind `LspLanguage`: 32 of OpenCode's
34 built-in ids/extensions with each server's
well-known stdio command/args, aliases and a
`BOC_*` env override. Definitions only — resolution
is PATH / env override / trusted config `command`,
never a download. `detect_project_servers` does one
extension-presence walk, marker detection first
(Cargo/tsconfig/package/deno.json), then catalog or
usable custom servers with files present, one
catalog server per extension claim (deno behind
typescript). `diagnose` scans filter out catalog
servers whose command does not resolve and attach
their ids as `unavailable_servers` to every report
(text NOTE + JSON); forced/file-target runs keep
the install-hint error. Doctor and the `boc lsp`
listing group not-installed catalog servers into
one line/check; `--json` lists all 32. Round 308
added csharp (`csharp-ls server --stdio`), fsharp
(`fsautocomplete`, `AutomaticWorkspaceInit` default
on), julials (`julia` + LanguageServer.jl
`runserver()` from the default environment; no
`--project` invented) and oxlint (`oxlint --lsp`,
registered last — its extensions overlap
typescript/vue/astro/svelte, which keep a
file/scan unless disabled/remapped; force by name
to run it; OpenCode's project-dependency
requirement is not gated, as with typescript).
Not defined: eslint (no standalone stdio command)
and razor (VS Code C# extension) — custom-server
route only.

## LSP implementation + call hierarchy (round 282)

`LspOperation` gains `goToImplementation`,
`prepareCallHierarchy`, `incomingCalls` and
`outgoingCalls` (all nine OpenCode operations);
initialize advertises `implementation`
linkSupport + `callHierarchy`. Implementation
results reuse `parse_locations`; hierarchy
results parse in `parse_calls` into `LspCall`
entries (confined paths, cleaned name/detail,
deduped call sites capped per entry, opaque
`data`/`tags` never carried). Incoming/outgoing
are protocol two-step in `PooledServer::query`:
prepare first, validate + size-cap the first
item, send it back verbatim (no position);
no usable item is an honest refusal, not an
empty result. `LspPool::query` also returns the
prepared item's URI so outgoing call sites are
labelled with the prepared document (counted
omitted when it is outside the root). Same
pool/gate/config as diagnostics; CLI position
requirement reads `LspOperation::needs_position`.

## Live merged worktree.directory config (round 289)

`merged_config::parse_worktree_value` validates
each layer's `worktree` object through
`worktrees::validate_worktree_directory`
(non-empty, capped, no control characters, no
`{env:…}`/`{file:…}` references — never
substituted — and no `~user` form; refusals
name the key/problem only, other sub-keys are
named as not applied) into
`MergedConfig::worktree`
(`worktrees::WorktreeSettings`, directory +
source; `None` = sibling
`<repo>.boc-worktrees/` default). Trusted
layers apply global → `OPENCODE_CONFIG` →
user, later wins; a project value warns and
is ignored (OpenCode honours it; here a
checkout must not choose where on disk another
checkout is written — `boc import` is the
explicit trust act, like `shell`).
`WorktreeSettings::resolved_parent` resolves
relative paths against the repo's main
checkout, `~/` against home and absolute
paths as-is, lexically normalized;
`worktrees::create_worktree_in` creates under
that parent (slug appended, collisions
uniquify, a parent that is a file refuses
before git runs) for `boc worktrees create`,
`boc chat --worktree` and desktop
worktree-session creation. Existing
worktrees never move. `AppConfig` carries the
object raw (import preserves it;
inspection/`config get` show a usable
directory plus other key names or
`"invalid"`; wholesale set/unset refuses as
structured config); doctor, the dry-run
preview, worktrees list/create text+JSON and
the Settings merged row name the directory
and source.


## Native V2 precedence + CI Windows proof (round 296)

OpenCode's migration rule — a valid native V2
value beats its v1 alias regardless of key
order, an invalid V2 value overrides nothing —
now holds for agent/command definition maps
and fields: `agents::load_json_agents` tries
candidates per name in `agents` → `agent` →
deprecated `mode` order (mode entries forced
primary, built-in overrides keep their role),
`commands::load_json_commands` tries
`commands` → `command`, JSON agent
`system`/`disabled`/`model#variant` beat
`prompt`/`disable`/`variant`, frontmatter
`disabled:`/`maxSteps:` parse (steps wins),
and `merged_config::parse_snapshots_layer`
lets `snapshots` beat `snapshot`. Fallback
warnings name maps/keys only. `AppConfig`
carries the `mode` map raw (names-only
inspection, structured-edit refusal) like
`agent`/`agents`.

The near-black redesign was approved by the
owner 2026-12-18 11:17 Beirut; the Windows
build proof route is CI only, not his PC.
`.github/workflows/windows-build.yml`
(prepared locally, parked, manual-only,
read-only token, no secrets) runs cargo
test/clippy/fmt (incl. shell rustfmt) and UI
tests, then `cargo tauri build` for
allowlisted NSIS/MSI targets, hashes
installers + bare exe into SHA256SUMS.txt,
and uploads a 14-day artifact — no release,
signing or publishing. `release.yml` keeps
the SignPath `if: false` placeholder. This is
prepared, not proven: the shell has never
compiled on the authoring VM (webkit2gtk/gtk
missing) and no CI run exists until the owner
approves publishing, Actions is enabled, and
the workflow is dispatched.

## Command variants (round 297)

`commands::CustomCommand`/`ExpandedCommand` carry
`variant: Option<String>` beside the split
`model`: Markdown frontmatter and JSON entries
parse V2 `model#variant` and the V1 separate
`variant:` through the shared
`agents::split_model_variant` /
`agents::parse_variant_name` (V2 wins either
order, junk warns by key only). Application is
core `variants::apply_command_variant` (explicit
flag/picker > command variant > agent > config,
source `SamplingSource::Command`), resolving
declared variants by name from trusted/user
config against the final provider/model
(`resolve_declared_variant_named`); CLI and
shell capture `(name, eligible)` at command
expansion — eligible only when the command model
applied, or when no command model was given —
apply after the agent variant, re-run the preset
guard, and report by name (CLI dry-run
`command_variant`, shell DTO
`variant`/`variant_applied` + warnings, Settings
meta, turn toast). CI Windows proof is unchanged
from round 296: prepared, not proven, blocked on
the owner's publish go.

## Agent name ID override (round 298)

`agents::parse_agent_markdown` resolves the
effective agent ID after the frontmatter is read:
a valid `name:` (existing `valid_agent_name`
charset, case normalized) overrides the
file-stem ID, an invalid/empty/repeated-invalid
value warns by key only and overrides nothing,
and an invalid stem loads only with a valid
override. Built-in override forcing, system-agent
hiding and description/prompt inheritance key on
the effective ID; trust (`AgentSource::may_loosen`,
automatic-override model guard, trusted-only
system jobs) keys on the source, never the chosen
ID. `load_dir` parses every `.md` file and
inserts by effective ID (`entry().or_insert()`),
so first-definition-wins and Markdown-beats-JSON
hold across renames; shadowed files skip
silently, broken/oversize files report. JSON
entries keep the map key as ID. No slash/nested
IDs, no nested-directory discovery. CI Windows
proof is unchanged from round 296: prepared, not
proven, blocked on the owner's publish go.

## Provider env fallback chain (round 299)


OpenCode's provider `env` array is an ordered
credential-variable chain. `ProviderConfig` and
`ProviderPreset` carry it as `api_key_env`
(primary) + `api_key_env_fallbacks` (the rest,
declared order); `provider::api_key_env_chain`
is the one sanitizer (valid names only, trimmed,
de-duplicated, capped at 16 — an unusable name
is never looked up or echoed) and
`resolve_api_key_with_env` walks it at use time,
first set non-empty wins, naming the supplying
variable for key-source labels. Live merge
(`merged_config`) carries the chain from trusted
layers only and replaces it as a unit per layer;
project providers stay ignored. `boc import`
carries it whole; a valid `settings.apiKey`
wins over and clears it; redefining the custom
primary in Settings clears a stale chain.
Listings (models/config/import JSON, merged
summary, Settings, doctor) show names only.
`ChildModelPlan::Apply` boxes its
`ResolvedProvider` so clippy `-D warnings`
stays clean for the prepared Windows CI.
CI Windows proof is unchanged: prepared, not
proven, blocked on the owner's publish go;
the shell is still uncompiled on this VM
(webkit2gtk/gtk missing).

## Nested agent directories (round 300)

Agent discovery (`crates/core/src/agents.rs`
`load_dir`/`collect_agent_files`/`nested_agent_id`)
scans every existing Markdown agents root
recursively — project `.boc/agents` and
`.opencode/agent(s)`, user config `agents/`,
global `agent(s)` — and derives the agent ID
from the relative path components joined with
`/` on every OS (`team/reviewer.md` →
`team/reviewer`), case-normalized per segment.
Candidates load in sorted path order, so
first-definition-wins and Markdown-beats-JSON
hold for slash IDs exactly as for flat ones; a
JSON `agents."team/reviewer"` key is that same
agent, and a frontmatter `name:` may carry a
slash ID. `valid_agent_name` is the one ID
validator every surface shares (picker data,
`@mention`, `task` delegation, `--agent`,
command `agent:`, `default_agent`), so no
surface can accept an ID another refuses.
Trust follows the source directory, never the
nesting (project tighten-only, user/global may
loosen). Bounds are named in catalog errors:
6 nested directories, 2048 directories / 2048
Markdown files scanned per root, hidden
entries skipped, symlinks never followed.
Ancestor `.opencode` directories above the
project root are not walked. CI Windows proof
is unchanged: prepared, not proven, blocked on
the owner's publish go; the shell is still
uncompiled on this VM (webkit2gtk/gtk missing).

## Ancestor discovery (round 301)

`crates/core/src/paths.rs` `project_chain_dirs`
returns the project root, then each ancestor up
to and including the first directory containing
`.git` (file or directory, so linked worktrees
bound it too), nearest first, at most
`MAX_PROJECT_ANCESTORS` (16) ancestors; without
a boundary only the root is returned, so nothing
is inherited from arbitrary parent folders above
a checkout (OpenCode walks to the filesystem
root — stopping at the repo is the stated trust
deviation, the same boundary the AGENTS.md chain
uses). Agent, command and skill discovery
(`agents.rs`/`commands.rs`/`skills.rs`) load
their project sources (`.boc`, `.opencode`
Markdown + JSON maps, compat skill dirs, `.boc`
plugins) from the whole chain in that order, so
first-definition-wins gives the nearest
directory precedence; Markdown beats JSON and
`.opencode` JSON beats direct `opencode.json(c)`
across the chain, exactly as at a single root.
Every ancestor definition keeps project-layer
trust (agents tighten-only, no model redirect),
and an ancestor source whose canonical path
escapes the checkout (`canonical_within`, a
symlink pointing out) is named in the catalog
errors and skipped; in-repo symlinks load.
Merged-config keys from ancestor files are not
merged yet — only their agent/command maps load.
CI Windows proof is unchanged: prepared, not
proven, blocked on the owner's publish go; the
shell is still uncompiled on this VM
(webkit2gtk/gtk missing).

## Ancestor merged config (round 302)

Merged config (`merged_config.rs`
`warn_project_keys`) and formatter discovery
(`formatters.rs`) walk `project_chain_dirs`
farthest-first — `.opencode` file before the
direct file in each directory — so a monorepo
root's `opencode.json` keys apply when a package
is opened. Every ancestor file is a project
layer: tighten-only keys apply, trusted-only
keys warn and are ignored, `default_agent`
candidates resolve nearest-directory-first and
still lose to trusted/user values. Sources are
named by distance via
`paths::project_config_source`
(`ancestor project (../../opencode.json)`, root
labels unchanged); an ancestor file resolving
outside the checkout (symlink) is named and
skipped, and a trusted global/custom file in
the chain stays exempt. Ancestor
`instructions`/`skills` entries carry a
non-serialized `base_dir` (the ancestor
directory) and resolve/confine there.
CI Windows proof is unchanged: prepared, not
proven, blocked on the owner's publish go; the
shell is still uncompiled on this VM
(webkit2gtk/gtk missing).

## Ancestor import (round 303)

`config::import_opencode_json_with_ancestors`
backs `boc import --ancestors`, the explicit
opt-in closing round 302's import limit; plain
`import_opencode_json` still reads only the
named file. The chain is `project_chain_dirs`
from the named file's project directory (a
named file inside `.opencode/` starts at its
parent), each directory contributing its
`.opencode` slot then its direct slot
(`.jsonc` wins a slot), farthest-first,
deep-merged (`deep_merge_import`: objects merge,
everything else replaces), with the named file
re-applied last so it always wins. Ancestor
layers are strict (`read_ancestor_import_layer`:
symlinked, escaping the checkout, oversized,
invalid or non-object refuses the whole import
by distance-named source, values never echoed,
nothing written) where live discovery skips
with a warning — the user asked for the whole
chain, so a partial import would be a config
they did not ask for. The merged root feeds the
existing `import_opencode_str`, so every key's
import semantics (secret handling included) are
shared, not forked. CI Windows proof is
unchanged: prepared, not proven, blocked on the
owner's publish go; the shell is still
uncompiled on this VM (webkit2gtk/gtk missing).

## Variant stop persistence (round 304)

`ModelVariant` (`crates/core/src/variants.rs`)
serializes through a hand-written `Serialize`
impl, not the derived one: its only serialized
home is the native config file
(`providers[].model_variants` in `config.json`,
written by `boc import` and every later config
re-save), so it writes `options.stop_sequences`
back, closing the round-278 loss where a re-save
silently dropped a declared variant's `stop`.
`AgentModelOptions` keeps `skip_serializing` on
`stop_sequences` because agent listings
serialize it — listings stay names/count only,
and provider summaries carry `model#variant`
labels only. Deserialization was already
symmetric. A hand-edited native config bypasses
the declaration parser, so `config::summarize`
names an unusable persisted variant stop list
(provider/model/variant/field, values never
echoed) and every application path (primary and
child via `apply_sampling_with_variant`, command
via `apply_command_variant`) goes through
`AgentModelOptions::validated_stop_sequences`,
so an invalid list never reaches the wire. CI
Windows proof is unchanged: prepared, not
proven, blocked on the owner's publish go; the
shell is still uncompiled on this VM
(webkit2gtk/gtk missing).

## htmlbeautifier stdin/stdout formatter (round 305)

`FormatterDef` (`crates/core/src/formatters.rs`)
carries a private `mode`: `InPlace` for every
built-in/custom entry except `htmlbeautifier`,
the 26th built-in (`.erb`, registered between
`standardrb` and `dart`), which is
`StdinStdout` because that tool has no in-place
mode. `run_formatter` feeds the file bytes on
stdin with no file argument, captures stdout
bounded at 8 MiB (stderr drained capped at
64 KiB, same 30s timeout/kill as in-place), and
writes back only after
`validate_stdin_stdout_output` passes
(non-empty for non-empty input, valid UTF-8,
in-cap) and the file still equals what was
read; refusals name the reason only and leave
the file as written for the next match.
Write-back truncates through the existing path
(permissions/symlink behaviour matches the
triggering write/edit), and identical output
writes nothing. A trusted command override
containing `$FILE` switches the entry to
in-place; without one a stdin/stdout built-in
keeps its mode so options stay usable.
Project/ancestor config remains tighten-only
(disable only). Summaries expose `mode`
(`in_place`/`stdin_stdout`) to `boc formatters`
and the desktop DTO; DEMO stages the row,
labelled, persisting nothing. The validation
function is pure and OS-independent for the
prepared Windows CI; the fake-binary run test
is `cfg(unix)`. CI Windows proof is unchanged:
prepared, not proven, blocked on the owner's
publish go; the shell is still uncompiled on
this VM (webkit2gtk/gtk missing).

## Custom formatter config-object order (round 306)

`load_formatter_value` (`crates/core/src/formatters.rs`)
returns the parsed `"formatter"` value plus the order
its entry names appear in the config file, recovered by
`formatter_object_order`: a small scanner over the
JSONC-stripped, already-validated text that decodes
string escapes, skips whole values, ignores a
`"formatter"` nested in another object or inside a
string, keeps a duplicated name's first position (the
parsed value keeps the last, as in JS), and lets a
repeated top-level `"formatter"` key replace the order.
`apply_trusted`/`apply_project` merge through
`ordered_entries` (listed names in file order, then
any unlisted name sorted — an entry is never dropped
because of ordering), so new custom entries append in
config-object order per layer (global, then
`OPENCODE_CONFIG`, then user), redefining an existing
entry keeps its place, and project/ancestor layers
stay tighten-only. serde_json's global
`preserve_order` was deliberately not enabled: it
would change every JSON map the app writes (config
re-saves are documented sorted-key) for a
formatter-only need, and no dependency was added. The
stated limit follows from that choice: an app config
re-save rewrites the user `config.json` sorted, which
can normalize a hand-ordered `"formatter"` object
there; global/`OPENCODE_CONFIG`/project files are
never rewritten and keep their order. The scanner is
pure and OS-independent for the prepared Windows CI.
CI Windows proof is unchanged: prepared, not proven,
blocked on the owner's publish go; the shell is still
uncompiled on this VM (webkit2gtk/gtk missing).

## `air` formatter self-identification (rounds 307, 355)

The built-in `air` entry (`crates/core/src/formatters.rs`)
carries `Requirement::AirRFormatter` instead of plain
command presence: Go's live-reload tool shares the
`air` name, and OpenCode requires an "`air` command
that identifies itself as the R formatter".
`format_file` resolves the program first, then — only
for this requirement, only for a matched `.R` file with
formatters enabled — `air_identifies_as_r_formatter`
runs `<program> --help` in the project root with the
entry's configured environment, stdin closed, stdout
and stderr captured capped at 64 KiB each, killed past
5s (`kill_on_drop`). Identity is the pure
`air_help_identifies_r_formatter`: the first line
(stdout, else stderr) contains both `R language` and
`formatter`, exactly OpenCode's rule; later lines do
not count, the exit status is not part of identity,
and probe output is never echoed. A non-identifying,
hanging or unstartable command is skipped like an
absent requirement and the next match is tried — the
wrong tool is never invoked as a formatter, and the
probe executes nothing the format run itself would not
have. Round 355 caches a completed probe verdict for
the process lifetime, as OpenCode caches formatter
detection, instead of probing per `.R` format attempt:
the cache (bounded at 32 entries, least-recently-used
eviction, lock never held across the probe) is keyed
on the resolved program's canonical path, file
identity (device/inode on Unix, volume/file index on
Windows), length and modification time, the project
root (the probe's working directory) and a SHA-256
digest of the configured environment (values never
stored or echoed), so a swapped binary, a different
project or a changed environment re-probes and never
inherits a trusted verdict; the verdict is stored only
if the identity is unchanged after the probe. A
completed non-identifying verdict is cached for that
identity; a spawn failure, failed wait or timeout is
inconclusive — skipped for that attempt, never cached
— and when no key can be derived the probe runs per
attempt as before. Limits, stated plainly: the cache
dies with the process (a fresh CLI process re-probes
once), the key pins identity metadata rather than a
content hash (a deliberate in-place replacement
preserving identity, length and mtime is undetected —
and could print the identity phrases anyway, so this
is a name-collision guard, not a security boundary),
wrapper behaviour depending on mutable external state
or a swapped interpreter is undetected, the
check-then-run race remains, and only the `air` probe
is cached, not other formatters' requirement checks.
A trusted command override resets the
requirement to plain command presence, as with every
built-in; extensions/environment-only overrides keep
it, and project/ancestor config remains tighten-only.
Summaries expose the requirement text ("air command
identifying as the R formatter") to `boc formatters`
and the desktop DTO; DEMO stages the row, labelled,
persisting nothing. The identity function is pure and
OS-independent for the prepared Windows CI; the
fake-binary probe run test is `cfg(unix)`. CI Windows
proof is unchanged: prepared, not proven, blocked on
the owner's publish go; the shell is still uncompiled
on this VM (webkit2gtk/gtk missing).

## Agent create (round 357)

`agents::create_agent_file` behind
`boc agents create` (alias `boc agent create`;
parity rows 2/44; OpenCode `agent create`
non-interactive form, public CLI docs read as
page text 2026-12-18). The CLI parser is strict
(documented flags, `--flag=value`, `-m`,
`--tools` alias must agree with `--permissions`,
duplicates/unknown flags refuse by flag name,
values never echoed) and requires an explicit
name plus `--path`/`--description`/`--mode`/
`--permissions`: the interactive wizard is not
built and no model is contacted for a prompt or
identifier (without `--prompt` the body
restates the description). Core validates the
name (nested slash IDs, built-ins refuse),
description (one line, capped), model
(`provider/model` form) and permission names
(documented eleven, `all`, `none`/empty;
unknown refuses un-echoed), renders frontmatter
naming every gate — allowed only where a
documented permission covers it, denied
otherwise, MCP/question/memory/git included —
plus a `tools:` map of `false` entries only, so
creation cannot re-enable a globally disabled
tool. `edit` covers `write`, `lsp` covers
diagnostics, `glob`/`grep` are one search
family (rounds 344/345); the CLI names each
expansion. The rendered text is parsed back
with `parse_agent_markdown` and must load
warning-free with exactly the requested fields
and gate decisions before any write (quoted
description/model round-trip via JSON-escape
decoding in `unquote`). Writes are create-new
only under `<config-dir>/agents/`: existing or
case-variant files refuse, symlinked components
at/below `agents/` are never followed, dry-run
creates nothing, and a same-name agent already
loading elsewhere is a precedence warning. No
desktop/DEMO surface. CI Windows proof is
unchanged: prepared, not proven, blocked on the
owner's publish go; the shell is still
uncompiled on this VM (webkit2gtk/gtk missing).

## Sanitized session export (round 359)

`boc sessions export --sanitize` renders through core
`export_from_store_with_options(..., sanitize=true)`, which
redacts in `sanitize_export_parts` before the existing
Markdown/JSON renderers run: title, project/worktree paths
and branch, parent/agent labels, message/reasoning/
tool-result text, tool arguments, image data/names, task
contents and summary text become `[redacted: N chars]`
(arguments `{"redacted": true}`), keeping ids, timestamps,
roles, tool names, counts, char lengths, todo
status/priority and the summary model. The returned session
is the redacted one so CLI reports cannot echo the title.
JSON adds `"sanitized": true` only when sanitized
(unsanitized bytes keep their shape), Markdown gains a
`Sanitized: yes` line, and `parse_session_export` refuses
any sanitized marker that is not exactly `false`, so a
sanitized file can never be restored as a hollow session;
backups always export unsanitized.

## Archived-at-creation chat sessions (round 362)

`boc chat --archived` (parity rows 14/37; OpenCode
`run --archived`, public CLI docs read as page text
2026-12-19) creates a fresh, worktree or fork session
already archived. Core owns the invariant:
`SessionStore::create_archived`,
`create_worktree_session_archived` and
`fork_with_archived` stamp `archived_at` with the
creation moment inside the same insert/transaction as
the row (and, for a fork, the copied transcript), so
there is no briefly-active window and no second update
that could fail after the turn starts. The CLI refuses
`--session`/`--continue` (existing-session organisation
is never a turn side effect) and `--no-save`, previews
`session.archived: true` under `--dry-run` without
creating anything, and stamps `archived: true` on the
`--json` session/result lines only when the flag is
set, leaving unset output byte-identical. The session
is otherwise ordinary stored state: searchable, listed
under `sessions --archived`, skipped by `--continue`,
refused by `--session` until the explicit
`boc sessions unarchive <id>`. CLI-only; the desktop
shell is unchanged and remains uncompiled on this VM.

## Desktop sanitized export (round 361)

The desktop `/export --sanitize` form (parity row 14)
reuses the round-359 core path exactly: the UI parses
one `--sanitize` flag on either side of the format
(duplicate refuses by name, status never combines,
junk refuses unrepeated, sanitized forms wait mid-turn)
and passes `sanitize: true` to the shell's
`export_session`, which calls
`export_from_store_with_options(..., sanitize)` — no
JS redaction exists. The dialog title and the
`-sanitized` suggested name (built from core's redacted
title) mark the file, and the result reports
`sanitized` plus the redacted title, so the stored
title is never echoed for a redaction export.
Unsanitized export keeps its old invoke shape and
fallback download byte for byte. DEMO and an older
shell without `export_session` cannot run core, so
they refuse a sanitized request and download nothing
rather than falling back unsanitized; `/export status`
states which route applies. The shell remains
uncompiled on this VM (webkit2gtk/gtk missing);
contract/UI/DEMO tests only.

## MCP debug diagnostics (round 360)

`mcp::mcp_debug_report` is the offline diagnostics view
behind `boc mcp debug [--json] <id>` (parity row 44;
OpenCode `mcp debug <name>`, public CLI docs read as
page text 2026-12-19). For one installed (user +
trusted-merged, policy-filtered) server it aggregates
entry state, redacted target, env/header names, OAuth
capability and stored sign-in presence (reusing
`mcp_auth_statuses`, so the keyring lookup happens only
for OAuth-capable servers and an unreadable keyring is
unknown, never absent), header credential, OAuth
registration presence, timeouts, protocol/codemode/
pool/cwd presence, the structural `problem()` and
unapplied-field `notes()`, a verdict (`problem` /
`disabled` / `needs_sign_in` / `sign_in_unknown` /
`ready_to_check`, in that precedence) and next steps.
Nothing is contacted or spawned and no OAuth flow
starts — `boc mcp check <id>` stays the explicit probe,
named only when the entry is structurally ready; exit
is 1 only on a problem entry. Values never travel:
names/counts/presence only. No desktop/DEMO surface.
CI Windows proof is unchanged: prepared, not proven,
blocked on the owner's publish go; the shell is still
uncompiled on this VM (webkit2gtk/gtk missing).

## MCP auth status / logout (round 358)

`mcp::mcp_auth_statuses` is the presence-only view behind
`boc mcp auth list|ls` and `boc mcp logout <id>` (parity
row 44; OpenCode `mcp auth list`/`ls`/`logout`, public CLI
docs read as page text 2026-12-18). Over the installed
(user + trusted-merged, policy-filtered) servers it
classifies OAuth capability — declared `auth: "oauth"` /
`oauth: {...}` and not `oauth: false` — and, only for
capable servers, stored sign-in presence from the OS
keyring (`signed_in` / `not_signed_in` / `unknown`; an
unreadable keyring is unknown, never absent, and token
values are never read into a report). An `Authorization`
header is named by presence as a credential a keyring
logout leaves in place. Logout previews by default;
`--yes` deletes only the keyring entries (tokens +
server-issued client secret, via `forget_mcp_sign_in`,
presence check first), the entry stays, a removed
server's kept sign-in can still be cleared by exact id,
and a case-variant id refuses (keyring accounts are
case-sensitive). Terminal sign-in (`mcp auth <name>`)
refuses naming the desktop browser flow; `mcp debug`
landed in round 360 as offline diagnostics (`boc mcp
check` is the connectivity probe). `boc mcp ls` is the documented catalog alias.
No desktop/DEMO surface. CI Windows proof is unchanged:
prepared, not proven, blocked on the owner's publish
go; the shell is still uncompiled on this VM
(webkit2gtk/gtk missing).

## Provider auth status (round 356)

`crates/core/src/auth.rs` is the presence/source view
behind `boc auth list|ls` and `boc auth logout` (parity
row 39; OpenCode `auth list`/`ls`/`logout`, public CLI
docs read as page text 2026-12-18). For every resolvable
provider over the merged config it reports the primary
key source in chat resolution order — first set
non-empty variable in the env chain, then the OS
keyring, then a literal config key — plus also-present
sources, configured/config-only and enabled/disabled
state. Presence and labels only: no key value is
returned or formatted, an invalid configured env-var
name is neither looked up nor named, an empty keyring
entry counts as absent (matching chat), and an
unreadable keyring is `unknown`, never absent, so a
Settings-saved key cannot read as logged out from a
terminal that cannot open the keyring. The CLI parser
is strict and never echoes argument values (a pasted
key must not bounce back); `auth login` refuses by
name storing nothing (interactive secret entry and
subscription/OAuth flows parked), and logout previews
by default with `--yes` deleting only the keyring
entry via `keyring_store::logout_provider_api_key`
(presence check first, so an unreadable keyring errors
before anything is deleted), naming env/config keys
that still authenticate afterwards. There is no
`providers` alias, account switch, credential export
(deliberately: it would print secrets) or desktop/DEMO
surface. Listing reads keyring presence, unlike
`boc models`/`boc doctor`. CI Windows proof is
unchanged: prepared, not proven, blocked on the
owner's publish go; the shell is still uncompiled on
this VM (webkit2gtk/gtk missing).

## Provider timeouts (round 309)

`provider::ProviderTimeouts` carries the three
provider-wide limits (`timeout`, `headerTimeout`,
`chunkTimeout`; each `Ms(u64)` or `Disabled`,
serialized as a number or `false`) on
`ProviderConfig` and `ProviderPreset`, resolved
through `resolve_provider` into
`OpenAiClient::with_timeouts`. Live merge
(`merged_config::parse_provider_timeouts`) reads
v1 `options.*` then native V2 `settings.*` from
trusted layers only — valid V2 wins field-for-field
in-entry, invalid warns by field name un-echoed and
overrides nothing, higher trusted layers replace
per field, project providers stay ignored whole.
`boc import` carries the same shapes; native
`config.json` stores `timeouts: {...}` (known key)
and inspection names an out-of-range hand-edited
field, which application ignores. Enforcement is
per attempt in the shared client: `send_attempt`
bounds the header wait against the whole-request
remaining time, body/stream reads bound each chunk
gap the same way, and expiry is a named top-level
error. `chunkTimeout` also rebuilds reqwest's
read-silence backstop (configured value + 30s grace
so the named deadline wins; `false` removes it);
absent fields keep the standing 15s connect / 300s
read / no total-header deadline, and the connect
limit always stands. Header/total timeouts before
headers retry under the opt-in retry policy;
body/chunk timeouts never retry. Listings (models
text/JSON, config, import JSON, merged summary,
Settings, custom-provider DTO) show counts/`off`
only. CI Windows proof is unchanged: prepared, not
proven, blocked on the owner's publish go; the
shell is still uncompiled on this VM
(webkit2gtk/gtk missing).

## Provider setCacheKey (round 310)

`set_cache_key: Option<bool>` rides `ProviderConfig`
and `ProviderPreset` (native spelling
`set_cache_key`, preset serialization
`setCacheKey`), resolved through `resolve_provider`
into `OpenAiClient::with_set_cache_key`. Live merge
(`merged_config::parse_provider_set_cache_key`)
reads v1 `options.setCacheKey` then native V2
`settings.setCacheKey` from trusted layers only —
valid V2 boolean wins in-entry, non-boolean warns
by field name un-echoed and overrides nothing,
higher trusted layers replace either way, project
providers stay ignored whole; `boc import` carries
the same shapes and native `config.json` stores
`set_cache_key` (known key). The client injects
`prompt_cache_key` in `body_for`, the one body
builder behind chat and streaming, only when the
flag is `true` and the preset is not Experiential
Labs (free-route guard, same rule as
`parallel_tool_calls`); `false`/absent produce the
byte-identical pre-round body, and `GET /models`
never carries a key. The value
(`provider::prompt_cache_key`) is a truncated
SHA-256 of provider id + model + conversation head
(system + first user message, capped), stable
across a session's turns, distinct across
sessions/projects/models, and never printed or
listed — surfaces (models text/JSON, config, import
JSON, merged summary, Settings, custom-provider
DTO) show the boolean state only. OpenCode's
designated-provider default (key unless disabled)
is deliberately not adopted. CI Windows proof is
unchanged: prepared, not proven, blocked on the
owner's publish go; the shell is still uncompiled
on this VM (webkit2gtk/gtk missing).

## Provider body (round 311)

`body: BTreeMap<String, Value>` rides
`ProviderConfig` and `ProviderPreset` (native and
OpenCode spelling both `body`), resolved through
`resolve_provider` into `OpenAiClient::with_body`.
Live merge (`merged_config::parse_provider_entry`)
reads it from trusted layers only — project
providers stay ignored whole — merging
field-for-field like headers; `boc import` carries
the sanitized fields and native `config.json`
stores `body` (known key). Sanitizing
(`provider::sanitize_provider_body`) refuses
reserved keys (model/messages/stream/
stream_options/tools/tool_choice/
parallel_tool_calls/prompt_cache_key), unusable
field names, nesting past 8, more than 32 fields
or 16 KiB serialized — at parse, import,
inspection and again at send — warning by field
name with values never echoed. `{env:NAME}`
string values resolve at client build; an unset
reference drops the field. The client merges the
fields in `body_for` under the turn's own fields
(a set sampling/limit/tool field always wins),
never for Experiential Labs (free-route guard),
and `GET /models` carries nothing. Surfaces show
field names only (`body_keys`); preset, config and
client `Debug` show body/header names, never
values. Per-variant `body`/`headers` overrides stay
not applied (round 312). CI Windows proof is
unchanged: prepared, not proven, blocked on the
owner's publish go; the shell is still uncompiled
on this VM (webkit2gtk/gtk missing).

## Per-model body/headers (round 312)

`model_request: BTreeMap<String,
ModelRequestConfig>` (per-model `headers` +
`body`) rides `ProviderConfig` (native spelling
`model_request`) and `ProviderPreset`, resolved
through `resolve_provider` into
`OpenAiClient::with_model_request`. Live merge
reads `models.<id>.headers`/`body` from trusted
layers only, field-for-field per model; import
carries the sanitized fields; a disabled model
drops its overrides. The client keys overrides
by the exact model a chat/stream request names:
model `body` deep-merges over provider `body`
(`provider::merge_body_fields` — nested objects
merge, scalars/arrays replace), the combined map
is sanitized to the round-311 bounds, and the
result merges under the turn's own fields, never
for Experiential Labs. Model headers replace
same-name provider headers case-insensitively
(`headers_for`) on chat/stream only; `GET
/models` carries provider headers alone.
Reserved body keys/headers are refused at parse,
import, inspection and send, warned by model +
field name, values never echoed; `{env:NAME}`
resolves at client build. Surfaces show
name-only labels (`model_request_labels`).
Per-variant `body`/`headers` stay not applied:
variant identity is not threaded to the
per-provider client. CI Windows proof is
unchanged: prepared, not proven, blocked on the
owner's publish go; the shell is still uncompiled
on this VM (webkit2gtk/gtk missing).

## Per-variant body/headers (round 313)

`ModelVariant` carries `headers`/`body` beside its
allowlisted sampling overlay, persisted inside
native `model_variants` and parsed from trusted
layers only (v2 `variants[]` and v1 sub-objects),
merging field-for-field across trusted layers with
a disable replacing the variant whole.
`resolve_provider` derives
`variant_request: BTreeMap<model, BTreeMap<variant,
ModelRequestConfig>>` on the preset (disabled
variant/model dropped), resolved into
`OpenAiClient::with_variant_request`. Variant
identity is threaded per turn/child, never stored
in the client as a standing selection:
`OpenAiProvider::with_variant` stamps
`ChatRequest.variant` (identity only, never sent),
CLI/desktop select the primary agent's or command's
declared variant (command wins for request
overrides), and a named child's plan carries its
own variant identity through
`with_sampling_params_and_variant`, clearing the
parent's; a project agent's child variant
body/headers are named not applied. The client
keys overrides by exact model + variant: variant
`body` deep-merges over provider then model body,
the combined map is sanitized to the round-311
bounds, and the result merges under the turn's own
fields, never for Experiential Labs; variant
headers replace same-name provider/model headers
case-insensitively (`headers_for`) on chat/stream
only, and `GET /models` carries provider headers
alone. Sampling-named body fields keep the variant
overlay route and are not stored raw. Reserved
body keys/headers are refused at parse, import,
inspection and send, warned by model, variant and
field name, values never echoed; `{env:NAME}`
resolves at client build and an unset reference
drops the field/header. Surfaces show name-only
labels (`variant_request_labels`, declared-variant
labels with request names). CI Windows proof is
unchanged: prepared, not proven, blocked on the
owner's publish go; the shell is still uncompiled
on this VM (webkit2gtk/gtk missing).

## Model ID alias (round 314)

`models.<id>.modelID` (verified against
opencode.ai/docs/models, /providers, /config) is
stored as `model_wire_ids: BTreeMap<alias, wire>`
on the merged provider, native config and preset.
The map key remains the selectable identity
everywhere — sessions, defaults, variants,
per-model/variant overrides, usage and pricing —
and only the request body's `model` field is
substituted, centrally in `OpenAiClient::body_for`
via `wire_model_for`: exact match, one step,
never chained, so chat, stream, title/small-model
and child clients built through
`OpenAiClient::from_preset` all inherit it with no
per-call threading. Trusted/user layers only
(project provider entries stay ignored whole, so
a checkout cannot redirect spend); a higher
trusted layer replaces the wire id, omission
keeps lower aliases, disabled aliases drop, and
an alias on a built-in preset becomes selectable
beside the static list with unknown
context/pricing (nothing inherited from the wire
id — a stated limit). Experiential Labs can never
be remapped: parse, import, inspection,
resolution, labels and the client all refuse it.
Unusable ids (empty, >256 chars,
whitespace/control, `#`, braces — so unresolved
`{env:…}`/`{file:…}` are refused, not sent) warn
by provider/model/field, values un-echoed; inner
`id` still warns as not a wire spelling. Surfaces
list `alias -> wire` (`boc models`/`config`/
`import`, Settings merged + custom rows) and chat
dry-run names the wire model. CI Windows proof is
unchanged: prepared, not proven, blocked on the
owner's publish go; the shell is still uncompiled
on this VM (webkit2gtk/gtk missing).

## Model metadata (round 315)

`models.<id>.name`/`limit`/`cost`/`capabilities` parse in core
(`provider::parse_model_metadata`, both cost spellings and the v1
`modalities` spelling), merge field-for-field from trusted/user layers
only in `merged_config` (project provider entries stay ignored whole),
carry through `boc import`, and persist natively as `model_metadata`.
`resolve_provider` applies them onto catalog entries (display name,
context/input/output limits, input/output/cache prices,
tools/temperature/modalities) and makes a metadata-only model on a
built-in preset selectable; live `GET /models` entries are overridden
field-for-field in the client. Compaction measures against
`ModelInfo::effective_context` (`limit.input` capped at
`limit.context`) in CLI and shell; pricing (`usage::ModelPricing`)
prices the reported cache split at the declared cache rates. The
shared client guards the wire by exact model: tools/temperature
declared off are withheld, a stated max_tokens is capped at
`limit.output`, and image input is refused pre-send when declared
input modalities exclude `image`. Experiential Labs never takes
metadata (standing free identity, 655360 context, 128000 output,
low/high/max only). No fallback assumptions are adopted for undeclared
models.

## Context-tiered pricing (round 316)

`cost.tiers` context bands and the v1 `cost.context_over_200k` band
parse in `provider::parse_model_metadata` into
`ModelMetadata.cost_tiers` (`types::ModelCostTier`, at most 8, sorted
by threshold, `context_over_200k` wins its threshold), merge as one
field from trusted/user layers only, persist inside native
`model_metadata`, and land on `ModelInfo.cost_tiers` via `apply_to`
(a priced band clears a base-$0 free flag). `usage::ModelPricing`
carries the bands (also on a native `model_pricing` override) and
`cost_usd` prices the whole request at the highest band whose
threshold the prompt tokens exceed, cache split included; at or
below every threshold the flat band prices as before. The Models.dev
catalog parser (`catalog::parse_cost_tiers`) shows published bands
read-only in CLI/desktop listings. `cost.multipliers` warns as not
applied (time semantics unverified). Experiential Labs never takes
bands.

## Model compatibility (rounds 317/318)

Provider/model `compatibility` parses in
`provider::parse_compatibility` into `ProviderCompatibility`
(the OpenAI-Chat fields `reasoningField`, `requireReasoning`,
`maxTokensField`, `requireFinishReason`,
`requireAssistantAfterTool`, `supportsPromptCacheKey`,
`streamUsage`, `cacheFormat`; fields read by other APIs warn
by name as not applied, values never echoed, structural
message field names refused, booleans must be booleans,
`cacheFormat` is `anthropic`/`alibaba`). Provider values
apply to every model; a model's own values (inside
`ModelMetadata.compatibility`) override field-for-field in
`OpenAiClient::compatibility_for`. Trusted/user layers merge
field-for-field (`merged_config`), `boc import` carries both
(provider native `compatibility`, model inside native
`model_metadata`), and hand-edited unusable native values are
config-inspection errors. On the wire (`OpenAiClient::body_for`,
so agent steps, children, titles and summaries inherit it),
prior assistant reasoning is restored under the declared
`reasoningField` (undeclared keeps the standing omission;
`requireReasoning: true` puts the field — or
`reasoning_content` when none is declared — on every prior
assistant message, empty when none), a stated output cap is
sent as the declared `maxTokensField` beating a configured
body default under the other spelling,
`requireAssistantAfterTool: true` inserts an assistant
message between a tool result and the next user message,
`cacheFormat` marks the last tool definition (`anthropic`
only), the system prompt and the latest message with an
ephemeral `cache_control` on the last content block (no
content block, no marker; no lifetime sent), `streamUsage`
sets or withholds `stream_options.include_usage`, and
`supportsPromptCacheKey: false` withholds `prompt_cache_key`
even with `setCacheKey` (`true` alone enables nothing).
Streamed and non-streamed reasoning is read from the declared
field first, then the standing
`reasoning_content`/`reasoning`/`reasoning_text` fallback;
`requireFinishReason: true` makes a stream ending without
`finish_reason` a named incomplete-response error in
`SseStreamParser`. Unset fields keep the standing wire
byte-identical (OpenCode's defaults are not adopted). Catalog
compatibility is not fetched or applied, project provider
entries stay ignored whole, and Experiential Labs never takes
compatibility (route/identity cannot be reshaped).

## Cache lifetime (round 319)

Provider/model/variant `settings.cache.ttl` parses in
`provider::parse_cache_ttl` (a positive whole number plus
`ms`/`s`/`m`/`h`/`d`; sibling keys such as `warming` warn by
name as not applied, values never echoed, other model
`settings` keys warn the same way). The provider value rides
`ProviderPreset.cache_ttl`, the model value
`ModelMetadata.cache_ttl`, and a selected variant's value its
`ModelRequestConfig.cache_ttl`; `OpenAiClient::cache_ttl_for`
resolves variant over model over provider for the exact
model (a hand-edited native `model_request` ttl sits below
the metadata value). Trusted/user layers merge it
(`merged_config`, a higher layer replacing the provider
value, a variant keeping a lower layer's ttl when it omits
one), `boc import` carries all three (provider native
`cache_ttl`, model inside native `model_metadata`, variant
native `cache_ttl`), and hand-edited unusable native values
are config-inspection errors. On the wire
(`OpenAiClient::body_for`, so agent steps, children, titles
and summaries inherit it), `24h` is sent as
`prompt_cache_retention` and any other duration as
`prompt_cache_options.ttl`, sent as given; a configured
`body` field under either spelling wins and the ttl adds
nothing, unset sends nothing (byte-identical standing wire),
and no ttl is added to `cacheFormat` markers. Project
provider entries stay ignored whole and Experiential Labs
never takes a cache ttl.
## Reasoning default (round 320)

Provider/model `settings.reasoningEffort` (plus v1 provider
`options.reasoningEffort`, a valid V2 value winning) parses in
`provider::parse_settings_reasoning_effort` (minimal/low/medium/
high/max only, exact lowercase; anything else warns by field
name, value never echoed, and overrides nothing; sibling keys
such as `reasoningSummary` warn as not applied). The provider
value rides `ProviderPreset.reasoning_effort` and the model
value `ModelMetadata.reasoning_effort`;
`OpenAiClient::reasoning_effort_for` resolves model over
provider for the exact model. Trusted/user layers merge it
(`merged_config`, a higher layer replacing the provider value,
model metadata overlaying field-for-field), `boc import`
carries both (provider native `reasoning_effort`, model inside
native `model_metadata`), and hand-edited unusable native
values are config-inspection errors. On the wire
(`OpenAiClient::body_for`, so agent steps, children, titles
and summaries inherit it), it fills `reasoning_effort` only
when the turn set none — flag/config/agent/command/selected-
variant sampling and a configured `body.reasoning_effort` (or
nested `reasoning` object) win, unset sends nothing
(byte-identical standing wire). Project provider entries stay
ignored whole and Experiential Labs never takes it (its
low/high/max variants are chosen per turn).

## Verbosity default (round 321)

Provider/model `settings.textVerbosity` (plus v1
`options.textVerbosity` at both levels, a valid V2 value
winning) parses in `provider::parse_settings_text_verbosity`
(low/medium/high only, exact lowercase; anything else warns
by field name, value never echoed, and overrides nothing;
sibling keys such as `reasoningSummary` warn as not applied).
The provider value rides `ProviderPreset.text_verbosity` and
the model value `ModelMetadata.text_verbosity`;
`OpenAiClient::text_verbosity_for` resolves model over
provider for the exact model. Trusted/user layers merge it
(`merged_config`, a higher layer replacing the provider value,
model metadata overlaying field-for-field), `boc import`
carries both (provider native `text_verbosity`, model inside
native `model_metadata`), and hand-edited unusable native
values are config-inspection errors. On the wire
(`OpenAiClient::body_for`, so agent steps, children, titles
and summaries inherit it), it fills `verbosity` only when the
turn set none — agent/command/selected-variant sampling and a
configured `body.verbosity` (or nested `text` object) win,
unset sends nothing (byte-identical standing wire). Project
provider entries stay ignored whole and Experiential Labs
never takes it (its exact free route is not reshaped).

## Model options reasoning default (round 322)

Model v1 `options.reasoningEffort` parses in
`provider::parse_model_metadata` through the same
`parse_settings_reasoning_effort` validator as the V2
`settings` spelling (minimal/low/medium/high/max only, exact
lowercase; anything else warns as `options.reasoningEffort`
by field name, value never echoed, and overrides nothing;
sibling keys such as `reasoningSummary` and `include` warn
as not applied — Responses-API fields with no Chat
Completions counterpart here). It lands in
`ModelMetadata.reasoning_effort`, so merge, `boc import`,
listings, inspection and the wire default are exactly the
round-320 path: a usable model `settings.reasoningEffort`
wins over the options level, an unusable one leaves it
standing, and `OpenAiClient::body_for` fills
`reasoning_effort` only when the turn set none (turn,
variant and configured body win; unset byte-identical).
Project provider entries stay ignored whole and
Experiential Labs never takes it.

## Request encoding (round 323)

Provider/model/variant `settings.encoding` parses in
`provider::parse_settings_encoding` (exact lowercase
`none`/`gzip`/`zstd` only; anything else warns by field
name, value never echoed, and overrides nothing; v1
`options.encoding` is not a documented spelling and
warns through the option allowlist). The provider value
rides `ProviderPreset.encoding`, the model value
`ModelMetadata.encoding`, and a selected variant's value
its `ModelRequestConfig.encoding`;
`OpenAiClient::encoding_for` resolves variant over model
over provider for the exact model, so a model/variant
`none` turns a provider encoding back off. Trusted/user
layers merge it (`merged_config`, a higher layer
replacing the provider value, a variant keeping a lower
layer's encoding when it omits one), `boc import` carries
all three (provider native `encoding`, model inside
native `model_metadata`, variant native `encoding`), and
hand-edited unusable native values are config-inspection
errors. On the wire (`OpenAiClient::encoded_body`, so
agent steps, children, titles and summaries inherit it),
chat and streaming chat encode the JSON body once —
retries clone the wire bytes — and send a matching
`Content-Encoding`; `GET /models` has no body and is
unaffected, and a configured `Content-Encoding` header
is refused by name because the client owns it. Unset or
`none` sends plain JSON byte-identical to before with no
`Content-Encoding` header. `gzip` really compresses via
a std-only fixed-Huffman DEFLATE encoder with hash-chain
LZ77 (`provider::gzip_encode`); `zstd` sends a valid
zstd frame with raw/stored blocks
(`provider::zstd_encode`), which satisfies endpoints
requiring zstd framing but does not shrink the body in
this build — stated plainly wherever the setting is
named, never claimed as compression. Project provider
entries stay ignored whole and Experiential Labs never
takes an encoding.

## Provider transport (round 324)

Provider `settings.transport` parses in
`provider::parse_settings_transport` (exact lowercase
`http`/`websocket` only; anything else warns by field
name, value never echoed, and overrides nothing;
model/variant spellings warn as not applied —
provider-wide, like the timeouts). The value rides
`ProviderConfig.transport` through trusted/user merge
(a higher layer replacing it) and `boc import`
(native `transport`), then `ProviderPreset.transport`
and `OpenAiClient::with_transport` /
`OpenAiClient::transport`. `http` applies exactly:
HTTP is this client's only transport, so unset/`http`
requests are byte-identical to before. `websocket`
is carried so listings and import name it, labelled
`websocket (falls back to HTTP)`, and warns at config
load and on inspection — this OpenAI-Chat client has
no WebSocket channel for any route, so requests fall
back to HTTP, OpenCode's own stated fallback for such
routes; a WebSocket is never claimed. Hand-edited
unusable native values are config-inspection errors,
project provider entries stay ignored whole, and
Experiential Labs never takes a transport.

## Compaction type (round 325)

Provider/model `settings.compaction.type` parses in
`provider::parse_settings_compaction` (exact lowercase
`summary`/`native` only; a missing `type`, unknown
sibling keys, or any other value warns by field name,
value never echoed, and overrides nothing; a variant
spelling warns as not applied — the policy is
provider/model in OpenCode). The provider value rides
`ProviderConfig.compaction_type` through trusted/user
merge (a higher layer replacing it) and `boc import`
(native `compaction_type`); the model value rides
`ModelMetadata.compaction_type` (native
`model_metadata`) and wins over the provider value
(`ProviderPreset::compaction_type_for`). `summary`
applies exactly: local summary compaction is this
client's only kind, so unset/`summary` compaction is
unchanged. `native` is carried so listings and import
name it, labelled `native (falls back to summary)`,
and warns at config load and on inspection — this
OpenAI-Chat client has no Responses/native compaction
endpoint, so compaction falls back to the local
summary, no provider compaction endpoint is
contacted, no billed compaction request is sent, and
native compaction is never claimed. Hand-edited
unusable native values are config-inspection errors,
project provider entries stay ignored whole, and
Experiential Labs never takes a compaction type.

## Cache warming (round 326)

Top-level `warming` and provider/model
`settings.cache.warming` parse in
`provider::parse_warming_value` /
`provider::parse_cache_settings` (`false`/`true`/an
object with usable `interval`/`duration`; the object
`prompt` is accepted only at the top level and never
stored or echoed, and dropped on import; an unusable
shape/duration or an explicit interval not shorter
than its duration warns by field name, value never
echoed, and overrides nothing; a variant spelling
warns as not applied — warming is
top-level/provider/model in OpenCode). The top-level
value merges through trusted/user layers (a project
value may only disable it) into
`MergedConfig.warming`; the provider value rides
`ProviderConfig.cache_warming` through trusted/user
merge and `boc import` (native `cache_warming`); the
model value rides `ModelMetadata.cache_warming`
(native `model_metadata`) and wins over provider
over top-level (`ProviderPreset::cache_warming_for`).
`false` applies exactly: no warming is this client's
standing behaviour. An enabled value is carried so
listings and import name it, labelled
`enabled (not applied — no warming requests sent)`,
and warns at config load and on inspection — warming
requests are real, billed model requests and are
parked, so none is sent and warming is never
claimed. Hand-edited unusable native values are
config-inspection errors, project provider entries
stay ignored whole, and Experiential Labs never
takes warming.

## Model family/type/releaseDate (round 327)

`models.<id>.family` / `.type` / `.releaseDate` parse in
`provider::parse_model_metadata` into
`ModelMetadata.family` / `.model_type` / `.release_date`
(native `model_metadata`), from trusted/user layers only
through live merge and `boc import`; a project provider
entry stays ignored whole and Experiential Labs never
takes metadata. Types are the exact lowercase OpenCode
set (`chat`/`decision`/`image`/`video`/`realtime`/
`embedding`/`transcription`); release dates are a real
calendar `YYYY-MM-DD` or `YYYY-MM`; unusable values warn
by field name, value never echoed, and guess nothing.
Undeclared type defaults to chat. A declared non-chat
type is filtered out of the resolved chat model list
(built-in, configured, alias, metadata-only and live
`GET /models` discovery) while its metadata label still
names it as not offered for chat, and
`OpenAiClient::check_model_capabilities` refuses a chat
request naming it pre-send in the shared client, so
agent steps, subagent children, titles and summaries
inherit it and nothing is contacted or billed.
Family/releaseDate are carried and listed in the
metadata label; round 328 groups by family (below),
with no release-date sort.

## Model family grouping (round 328)

Declared `family`/`releaseDate` ride the catalog entry
(`ModelInfo.family` / `.release_date`, set by
`ModelMetadata::apply_to`) and
`provider::group_models_by_family` groups a provider's
offered models by family: groups in first-appearance
order, original order inside a group, an undeclared
model keeping its own place as a singleton, so an
undeclared listing is unchanged. It runs on the
resolved preset listing, on live `GET /models`
discovery after metadata applies and non-chat types
leave, and in the shell when configured models are
appended to a live list. `provider::model_family_groups`
is the machine-readable form (`boc models --json`
`model_families`, beside per-model `family`/
`release_date`); the text listing prints a
`family <name>:` heading with members indented, the
desktop picker optgroups by provider then family, and
`/model status` names a usable family/releaseDate.
Grouping is presentation only: selection, defaults and
requests are unchanged, and no release-date sort is
applied — OpenCode's Providers docs state the family's
grouping purpose and the date's shape, not a listing
order. Experiential Labs never takes metadata, so it
is never grouped.

## Expanded model selector object (round 341)

One core parser (`small_model::parse_model_selector`)
reads a model field as either the string form
`"<provider>/<model>[#variant]"` or OpenCode's
expanded object `{providerID, model, variant}`.
The provider id may contain neither `/` nor `#`;
the object model may contain `/` but not `#`
(the variant has its own field); unknown keys
warn by name, values never echoed. Root
`model`/`small_model` (trusted/user layers only,
project ignored whole) retain only provider +
model, so a root variant is named not applied;
JSON agent/command objects apply their variant
like `model#variant`, winning over a separate
`variant` field; system-agent jobs and
`small_model` name the variant not applied
(no sampling on those calls); `boc import`
carries the plain reference and native
`config.json` deserializes the object to the
same plain reference (unusable objects still
fail validation by field shape only).
Markdown frontmatter, CLI flags and
`boc config set` stay string forms.

## Response-format / tool-choice defaults (rounds 338–340)

Provider/model `settings.responseFormat` /
`settings.toolChoice` (or v1
`options.responseFormat` /
`options.toolChoice`, Chat spellings
`response_format` / `tool_choice`) are
parsed in core
(`parse_settings_response_format` /
`parse_settings_tool_choice` — text/json
only, `json_object` canonicalising to
json and a lone `{"type": …}` object
applying; round 340 adds the exact
specific-tool objects (AI-SDK
`{"type": "tool", "toolName": …}` and
Chat `{"type": "function", "function":
{"name": …}}`, no extra keys, usable
name only) carried as native
`tool_choice: "tool"` plus
`tool_choice_name`, a higher string
layer clearing a lower name, listings
naming `tool` only; round 339 adds the
exact bounded `json_schema` object —
16 KiB/depth/node caps, external `$ref`
refused, label-only listing — carried as
native `response_format: "json_schema"`
plus `response_schema`, a higher text/json
layer clearing a lower schema), carried on
the provider config/preset and in model
metadata as native `response_format` /
`tool_choice`,
merged field-for-field across trusted
layers only, and filled into the Chat
body by the shared client only when the
turn set none — model over provider,
explicit turn/agent/variant/flag/config
sampling winning, a configured
`body.response_format` winning and
`body.tool_choice` staying reserved.
Tool choice rides only beside tools
present in the final body (unset keeps
the standing `auto`; capabilities
withholding is not resurrected); the
specific-tool form additionally rides
only on a turn's opening call (last
message from the user) and only when
that exact tool is offered, so after
tool results `auto` returns and the
default cannot force a tool loop — a
stated deviation from a standing
force, and internal prose jobs set
`suppress_response_format_default` on
the request so titles/summaries stay
prose under a json default. A project
provider entry stays ignored whole and
Experiential Labs values warn and never
apply. DEMO stages provider text/none
with model json_schema/tool winning,
labelled, persisting nothing.

## Stop-sequences default (round 337)

Provider/model `settings.stopSequences`
(or v1 `options.stopSequences`, Chat
spelling `stop`) is parsed in core
(`parse_settings_stop_sequences`, an
array of 1..4 usable sequences —
non-empty, bounded, no duplicates,
verbatim; anything else warns by field
name, values never echoed), carried on
the provider config/preset and in model
metadata as native `stop_sequences`,
merged field-for-field across trusted
layers only, and filled into the Chat
body as `stop` by the shared client
only when the turn set none — model
over provider, explicit
turn/agent/variant/flag/config sampling
and a configured `body.stop` winning,
unset sending nothing. Sequences are
user text: listings, summaries, labels,
the shell DTO, Settings and Debug name
the count only. A project provider
entry stays ignored whole and
Experiential Labs stopSequences warns
and never applies. DEMO stages
provider count 3 with model count 2
winning, labelled, persisting nothing.

## Max-tokens default (round 336)

**Max-tokens default applies — provider/model `settings.maxTokens` sent as Chat `max_tokens`** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): the turn-level control already worked (`--max-output-tokens`, native top-level config, agent `options.maxTokens`, and a selected declared variant's maxTokens), but a provider- or model-level `maxTokens` warned as not applied, so a trusted config for an endpoint/model that wants a standing output cap could not set that default once. Verified 2026-12-18 against OpenCode's public Models documentation (page text read: provider and model entries customize requests with `settings`, provider values apply first, model values second, and the selected variant last; options are provider-specific and may be ignored or rejected by another provider package) and public OpenCode generation-option references (search results: `maxTokens` is the semantic output-token limit). Now a whole number in 1..1000000 (the standing bound every surface here validates against; zero would forbid any reply) parses at provider and model level from trusted/user layers only — v2 `settings.maxTokens` and v1 `options.maxTokens` at both levels, a usable settings value winning over the v1 spelling — merging field-for-field across trusted layers, carried through `boc import` as native `max_tokens` (provider entry and model metadata; hand-edited Experiential Labs or out-of-range values are inspection errors), and named in `boc models`/`boc config` text+JSON, import JSON, help, shell DTO and Settings (DEMO stages provider `8192` with model `4096` winning, labelled, persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). The shared OpenAI-Chat client fills the output cap only when the turn set none under either spelling: model wins over provider, and explicit flag/config/agent/command/selected-variant sampling and a configured `body.max_tokens` or `body.max_completion_tokens` all win over both, so agent steps, subagent children, titles and summaries inherit the same default; the filled value is capped at a declared `limit.output` and then sent under `compatibility.maxTokensField` when one is declared. Honest limits: unset sends nothing, so existing requests are byte-identical and the endpoint's own output default stands; a cap can truncate a reply (including a tool call) at the limit, which is why it is never sent unasked; an unusable, fractional, zero or out-of-range value warns by field name un-echoed and overrides nothing; a project provider entry stays ignored whole, so a checkout cannot cap or raise how much a turn may spend; `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; and Experiential Labs maxTokens warns and never applies (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only; headers ride except `Content-Encoding`, body never reshaped, own key never bundled or printed). Screenshot `docs/screenshots/max-tokens.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme; the fixture's project checkout naming `512` is shown ignored), and `docs/screenshots/merged-config.png`, `docs/screenshots/custom-provider.png`, `docs/screenshots/settings.png` and `docs/screenshots/model-status.png` were regenerated for the DEMO labels. Baseline verified first and matched round 335 exactly (Cargo 911: 906 unit, 116 CLI + 790 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1715/1715, so the round-334 UI discrepancy did not recur; DEMO check-ui 3515; parity 16/24/4; 331 screenshots valid). Validation: Cargo 914 passed (909 unit: 116 CLI + 793 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1720/1720, DEMO check-ui 3518 checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 332 screenshots valid. Transients: the first screenshot-script run wrote the max-tokens render over `seed.png` because its output path had not been renamed, caught immediately, fixed, and `seed.png` was regenerated from its own script; no validation failures remained. Shell uncompiled on this VM (webkit/gtk missing); Windows proof stays CI prepared, not proven — the manual unsigned secret-free `windows-build` workflow is not proven until publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only. Nothing published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Seed default (round 335)

Provider/model `settings.seed` (or v1
`options.seed`) is parsed in core
(`parse_settings_seed`, a whole number in
0..2147483647, seed 0 real; fractional,
negative and junk values warn by field
name un-echoed), carried on the provider
config/preset and in model metadata as
native `seed`, merged field-for-field
across trusted layers only, and filled
into the Chat body by the shared client
only when the turn set none — model over
provider, explicit turn/agent/variant/
flag/config sampling and a configured
`body.seed` winning, unset sending
nothing. A seed asks for best-effort
deterministic sampling; determinism is
not guaranteed and an endpoint without
seed support may ignore or reject the
field, so it is never sent unasked. A
project provider entry stays ignored
whole and Experiential Labs seed warns
and never applies. Listings, import,
help, the shell DTO and Settings name
the value; DEMO stages provider 7 with
model 42 winning, labelled, persisting
nothing.

## Top-k / min-p defaults (round 334)

Provider/model `settings.topK` /
`settings.minP` (or v1 `options.topK` /
`options.minP`) are parsed in core
(`parse_settings_top_k` /
`parse_settings_min_p`, a whole number
in 1..1000 / a finite number above 0
and at most 1; zero, fractional topK
and junk warn by field name un-echoed),
carried on the provider config/preset
and in model metadata as native
`top_k` / `min_p`, merged
field-for-field across trusted layers
only, and filled into the Chat body by
the shared client only when the turn
set none — model over provider,
explicit turn/agent/variant/flag/config
sampling and configured body values
winning, unset sending nothing. Both
fields are provider-specific
extensions, not OpenAI spec fields, so
they are never sent unasked and a
strict endpoint may reject them. A
project provider entry stays ignored
whole and Experiential Labs topK/minP
warn and never apply. Listings, import,
help, the shell DTO and Settings name
the values; DEMO stages provider
40 / 0.05 with model 20 / 0.1 winning,
labelled, persisting nothing.

## Penalties default (round 333)

Provider/model `settings.frequencyPenalty` /
`settings.presencePenalty` (or v1
`options.frequencyPenalty` /
`options.presencePenalty`) are parsed in core
(`parse_settings_frequency_penalty` /
`parse_settings_presence_penalty`, finite numbers
in -2..2), carried on the provider config/preset
and in model metadata as native
`frequency_penalty` / `presence_penalty`, merged
field-for-field across trusted layers only, and
filled into the Chat body by the shared client
only when the turn set none — model over
provider, explicit turn/agent/variant/flag/config
sampling and configured body penalties winning,
unset sending nothing. A project provider entry
stays ignored whole and Experiential Labs
penalties warn and never apply. Listings, import,
help, the shell DTO and Settings name the values;
DEMO stages provider 0.4 / 0.3 with model
0.6 / -0.2 winning, labelled, persisting nothing.

## Top-p default (round 332)

Provider/model `settings.topP` (or v1 `options.topP`) is
parsed in core (`parse_settings_top_p`, a finite number in
0–1 only, junk warns by field name un-echoed), carried on
the provider preset/config and in model metadata as native
`top_p`, merged field-for-field across trusted layers only
(a project provider entry is ignored whole), and resolved
in `OpenAiClient::body_for`: the model's value wins over
the provider's, the field is filled only when the turn set
none, and explicit flag/config/agent/command/selected-variant
sampling and a configured `body.top_p` — already in the
body — always win. Unset sends nothing (byte-identical
requests), and Experiential Labs never receives the field
(its exact free identity, 655360 context, 128000 output
and low/high/max variants are not reshaped by config).

## Temperature default (round 331)

Provider/model `settings.temperature` (or v1
`options.temperature`) is parsed in core
(`parse_settings_temperature`, a finite number in 0–2 only, junk
warns by field name un-echoed), carried on the provider
preset/config and in model metadata as native `temperature`,
merged field-for-field across trusted layers only (a project
provider entry is ignored whole), and resolved in
`OpenAiClient::body_for`: the model's value wins over the
provider's, the field is filled only when the turn set none, and
explicit flag/config/agent/command/selected-variant sampling and
a configured `body.temperature` — already in the body — always
win. Unset sends nothing (byte-identical requests),
`capabilities.temperature: false` withholding is not
resurrected, and Experiential Labs never receives the field (its
exact free identity, 655360 context, 128000 output and
low/high/max variants are not reshaped by config).

## Parallel tool calls default (round 330)

Provider/model `settings.parallelToolCalls` (or v1
`options.parallelToolCalls`) is parsed in core
(`parse_settings_parallel_tool_calls`, boolean only, junk warns by
field name un-echoed), carried on the provider preset/config and in
model metadata as native `parallel_tool_calls`, merged field-for-field
across trusted layers only (a project provider entry is ignored
whole), and resolved in `OpenAiClient::body_for`: the model's value
wins over the provider's, the field is filled only when the turn set
none and tools are actually present in the final body, and explicit
flag/config/agent/command/selected-variant sampling — already in the
body — always wins. Unset sends nothing (byte-identical requests),
no-tools calls send nothing, `capabilities.tools: false` withholding
is not resurrected, a configured `body.parallel_tool_calls` stays a
reserved key, and Experiential Labs never receives the field (its
exact free identity, 655360 context, 128000 output and low/high/max
variants are not reshaped by config).

## Service tier (round 329)

**Service tier applies — provider/model/variant `settings.serviceTier` sent as Chat `service_tier`** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): `serviceTier` warned as not applied at provider, model and variant level, so a trusted config naming a processing tier (a cheaper flexible lane, or a priority lane for latency) silently sent no tier at all. Verified 2026-12-18 against OpenCode's public Models documentation (page text read: provider, model and variant settings overlay in that order) and the OpenAI Chat Completions reference (search results: `service_tier` accepts `auto`, `default`, `flex`, `scale`, `priority` and `fast`, unset behaves as `auto`, and `fast` is reported back as `priority`). Now a usable exact-lowercase tier parses at provider, model and selected-variant level from trusted/user layers only — v2 `settings.serviceTier` and v1 `options.serviceTier` at provider/model level (a usable settings value wins over the v1 spelling), v2 variant `settings.serviceTier` and the v1 variant-object `serviceTier` — merging field-for-field across trusted layers, carried through `boc import` as native `service_tier` (provider, model metadata and variant alike; hand-edited unusable native values are inspection errors), and named in `boc models`/`boc config` text+JSON, import JSON, help, shell DTO and Settings (DEMO stages provider `flex`, model `priority` and variant `fast`, labelled, persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). The shared OpenAI-Chat client sends the most specific tier (selected variant over model over provider) as `service_tier` on chat/stream requests, keyed by the exact model and variant the request names, so agent steps and children selecting that variant carry it and other models or variants do not. Honest limits: unset sends no `service_tier`, so existing requests are byte-identical and the endpoint's own `auto` behaviour stands; a configured `body.service_tier` wins over the settings-derived tier; `fast` is sent as written and never remapped, so the endpoint may serve or report it as `priority`; a tier can change turn cost and speed and endpoint support is not guaranteed — this client sends the field and claims nothing about the tier actually served; because a tier can raise billing there is deliberately no agent option for it, and a project provider entry stays ignored whole, so a checkout or a project agent cannot raise turn cost; an unusable value warns by field name un-echoed and overrides nothing; `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; and Experiential Labs serviceTier warns and never applies (exact free identity, context 655360, output 128000, low/high/max only; headers ride except `Content-Encoding`, body never reshaped). Screenshot `docs/screenshots/service-tier.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme; the fixture's project checkout naming `priority` is shown ignored), and `docs/screenshots/merged-config.png`, `docs/screenshots/custom-provider.png`, `docs/screenshots/settings.png` and `docs/screenshots/model-status.png` were regenerated for the DEMO labels. Baseline verified first and matched round 328 exactly (Cargo 889: 884 unit, 116 CLI + 768 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1690/1690; DEMO check-ui 3490; parity 16/24/4; 324 screenshots valid). Validation: Cargo 893 passed (888 unit: 116 CLI + 772 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1694/1694, DEMO check-ui 3493 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 325 screenshots valid in both trees. Shell uncompiled on this VM (webkit/gtk missing); Windows proof stays CI prepared, not proven — the manual unsigned secret-free `windows-build` workflow is not proven until publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only. Nothing published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Chat --variant (round 368)

`boc chat --variant <name>` (OpenCode `run --variant`)
selects a model variant directly on one CLI turn.
Core `variants::parse_variant_flag` normalizes the
name exactly as agent/command variants (trimmed,
lowercased, shared charset, junk refused un-echoed),
and `variants::apply_variant` is the shared overlay
application behind `apply_command_variant`, now
taking the `SamplingSource` (`command` for a slash
command, new `variant` for the flag). The CLI applies
it after the agent and command variant layers against
the final provider/model, resolving declarations from
trusted/user config only
(`resolve_declared_variant_named`); the flag selection
replaces the agent/command variant identity threaded
to the client (a reasoning-level selection clears it),
explicit sampling flags win field-by-field, and the
preset guard re-runs. A typed name that is neither a
reasoning level nor declared enabled refuses before
storage/contact (catalog reasoning options are not
applied); Experiential Labs takes only low/high/max
levels and a declared overlay never reshapes it.
Dry-run reports `flag_variant` only when asked, so an
unset preview is byte-identical. CLI-only; the
desktop Reasoning picker already covers levels.

## Local-first share links (round 370, parity row 15)

Missing rows are built smallest first (share, custom
tools, TUI, serve/web/IDE). Core `share.rs` owns the
whole feature so CLI and desktop cannot drift:
`create_share` builds a redacted payload from the
stored session (system/reasoning/images/summary/
binding/organisation omitted; known secret shapes,
secret-named tool-argument keys, home paths and exact
project paths replaced, counts in `ShareRedaction`),
wraps it in a `better-opencode-share` v1 envelope with
a SHA-256 payload checksum and `hosted: false`, and
registers it in the `session_shares` table (no foreign
key, so deleting a session cannot erase a revocation).
The link form is `boc-share:v1:` + base64url of the
compact envelope, capped at 256k chars (refusal before
registering when a link is required); the bundle file
is the same envelope pretty-printed, capped at 16 MiB.
`parse_share` is strict (unknown fields, hosted
claims, checksum mismatch, smuggled system/reasoning/
image/binding payloads refuse), validates the payload
through the session-export importer, then re-redacts.
Import reuses `import_session_with_binding_options`
(fresh id, unbound unless a directory is named).
Unshare stamps `revoked_at`; open/import refuse a
share revoked in this library, and every surface
states handed-out copies cannot be recalled — there
is no hosted copy. Config `share`
(manual/auto/disabled) merges in `merged_config`
tighten-only for project layers (project `disabled`
sticks, project `auto` warns/ignored); `auto` is
reported, never applied. CLI: `boc share
create|open|import|list|unshare`, `boc sessions share`
alias, strict parsers, completions/help from the same
spec. Desktop: `create_share_link` / `share_status` /
`unshare_session` shell commands behind `/share`,
`/share status`, `/unshare` and palette entries; DEMO
and older shells refuse rather than sharing
unredacted. Shell remains uncompiled on this VM.

## Terminal UI (rounds 372 + 378 + 380, parity row 36)

`crates/cli/src/tui.rs` is a pure state machine + frame renderer
(headless-tested: composer editing, key handling, overlays,
streaming-event application, layout at several sizes) with a thin
runner owning the terminal through crossterm 0.29 (raw mode,
alternate screen, bracketed paste, mouse wheel, resize; restored
on quit, error and panic). It deliberately contains no second
agent loop: a submitted prompt spawns this binary as
`boc chat --json --session <id>` with `BOC_TUI_BRIDGE=1`. The
bridge is the only chat-side change — `question_available()` in
`main.rs` is `stdin_is_terminal() || tui_bridge()`, so the
`question` tool registers for the human in the TUI, and
permission/question prompts travel as the existing
`permission_request`/`question_request` JSONL lines, answered one
line each on the child's stdin with the CLI's own parsing; the
stderr prompt text is suppressed under the bridge so it cannot
corrupt the frame. Sessions/transcript come from core's
`SessionStore` on the shared database; after each turn the stored
transcript is reloaded over the streamed fragments. Non-TTY
stdin/stdout refuses before anything opens. One turn at a time;
round 378 queues further prompts (cap 10, in-memory) as captured
`QueuedPrompt` requests — session/mode/agent/model bound at queue
time, FIFO drain on a clean finish through `chat_args_for`, held
on stop/failure/other-session head until `/queue send-next`;
cancel kills the turn child, holds the queue and reloads stored
state. Round 380 adds composer `@` autocomplete in the same
pure state machine (`mention_token_at_cursor` mirrors core's
mention-token positions; `mention_items` mirrors the desktop
menu's agents-first ranking and caps; `pick_mention` inserts
text only, quoting paths that need it or share an agent's
name): the runner loads core's
`list_project_files_with_watcher` snapshot (launch folder,
merged `watcher.ignore`, cap 2000) before the alternate
screen and refreshes it after each turn, and the invocable
subagents come from `effective_agents` (overrides applied,
disabled/hidden excluded). Esc dismisses the menu for that
token without stopping a turn; permission/question overlays
close it; Enter with no row sends as typed. No MCP resources
in the TUI menu yet. See `docs/TUI.md` for keys and limits.

## Serve / web / attach / ACP (rounds 373–377, parity rows 37–38)

`crates/cli/src/serve.rs` is a std-only, thread-per-connection
HTTP/1.1 server plus three clients of the same turn contract.
Like the TUI it contains no second agent loop: a turn spawns
this binary as `boc chat --json --session <id>` with
`BOC_SERVE_BRIDGE=1` (the round-372 bridge generalized in
`main.rs`: `tui_bridge()` accepts either env name), so
providers, merged config, agents, permissions, MCP, custom
tools and the Experiential Labs guards are the one-shot CLI's.
The server binds loopback by default and refuses non-loopback
without `--allow-non-loopback`; every `/api/` call needs the
auth token (env, `--token-file`, or generated and printed
once; constant-time compare). Hardening is in the module:
Host allowlist (DNS rebinding), same-origin Origin check, no
CORS grant ever, header/body caps, chunked/duplicate-header
refusal, exact-match routes (no static-file serving), rate and
connection/turn concurrency caps, timeouts, CSP/no-store
headers. Turn streaming is SSE; permission/question asks block
the child and are answered via `/api/turns/{id}/answer` (one
line, newline injection refused) or cancelled via
`/api/turns/{id}/cancel`; a disconnected client cancels its
turn. `boc webui` is the same server serving one inline
near-black page (no external assets; token via URL fragment
into `sessionStorage`, then an Authorization header) — `boc
web` stays gated fetch/search. `boc attach` is the terminal
client (loopback URL by default; `--allow-remote` for plain
HTTP elsewhere). `boc acp` speaks minimal Agent Client
Protocol JSON-RPC over stdio (initialize, session/new,
session/load, session/resume, session/list,
session/prompt with `session/update` streaming and
`session/request_permission` reverse requests, session/cancel;
stdin on its own thread so streaming and client input never
block each other). No hosted mode, no TLS, no packaged IDE
extension, no built-in browser. See `docs/SERVE.md`.

Round 374 adds OpenCode's `run --attach <url>` spelling
without a second client: `translate_run_attach_args` in
`serve.rs` detects `--attach` in the `boc run` flag prefix
(plain `boc run` stays the shell runner; `--attach` after
the command word or `--` is verbatim shell text) and
rewrites the line to canonical `boc attach` argv — one
parser, one URL/token/loopback policy, one turn path.
`--auto` maps to the ask-only `--yes`, `--format json` to
`--json`, and `--continue`/`-c` (also on `boc attach`)
resumes the server's most recently updated non-archived
session via `pick_continue_session` over
`GET /api/sessions`. `--file`, `--share` and the shell runner's
`--cwd`/`--timeout` refuse by name in attach mode rather
than being dropped.

Round 375 makes `--fork` and `--variant` real on that
surface: `POST /api/sessions/{id}/fork` runs core's
session fork in the server (strict `{"title"?}` body,
201 with the branch + `source_id`, 409 while a turn runs
in the source so the copy is never half-written), and
the turn body gains an optional `variant` that is
shape-checked by the shared `parse_variant_flag`
(invalid → 400, value un-echoed) and appended to the
child argv as `--variant=<name>` — declared-variant
resolution and the Experiential Labs guard stay in the
chat child, the server interprets nothing. Attach (both
spellings, one parser) resolves `--session`/`--continue`
first, then forks via that endpoint before the first
turn; `--fork` without a session to branch refuses at
parse time. The inline web UI adds a Fork button and a
variant field feeding the same two routes.

Round 376 makes ACP `session/load` real (`acp_load` /
`acp_replay_updates` in `serve.rs`, `loadSession: true`):
strict params, top-level non-archived sessions only, the
stored project folder is the turn folder (a mismatched
client `cwd` or a vanished stored folder refuses by name),
and stored history replays as `session/update`
notifications before the result — system messages omitted,
images counted not inlined, chunks capped with the
truncation named. Prompt-after-load is the same chat
bridge child; image/audio blocks, `session/resume` and
client filesystem/terminal capabilities stay
unimplemented.

Round 377 makes ACP image prompt blocks real through the
existing image path (`acp_parse_prompt` / `acp_stage_images`
in `serve.rs`, `image_attachment_bytes` in core `types.rs`,
`promptCapabilities.image: true`): strict params/block
fields, core validation (count/size caps, media-type
allowlist, magic bytes matching `mimeType`, canonical
base64) before anything is staged, stored or contacted; a
block `uri` is metadata only and is never fetched or
opened. Validated bytes stage into a fresh CSPRNG-named
temp directory (0700/0600 on Unix, removed on drop — turn
end, error and cancel alike) and ride to the turn child as
`--image=<path>`, so configured `attachment.image` limits,
session storage and the provider wire form stay the
one-shot CLI's; the stored name is generated
(`acp-image-<n>.<ext>`), no client path is kept. The ACP
line cap rises to 16 MiB so a maximum image payload fits
one prompt line. `session/load` replay now inlines a
stored image as an image content block when it still
validates, and counts one that does not in a named
placeholder instead of sending its data. Audio blocks,
`session/resume` and client filesystem/terminal
capabilities stay unimplemented and unadvertised.

Round 379 makes ACP embedded-context blocks real
(`acp_parse_prompt` / `acp_embedded_uri_ok` /
`acp_embedded_mime_ok` in `serve.rs`,
`promptCapabilities.embeddedContext: true`): a
`{type: "resource", resource: {uri, mimeType?, text}}`
block inlines its text verbatim, in block order, under a
provenance header naming it client-supplied data, not
instructions (the round-248 MCP resource-attach shape).
Strict block/resource fields, at most 8 resources, and the
assembled prompt keeps the one 64k-character cap —
oversized refuses whole rather than truncating silently.
The `uri` is a label only (scheme-qualified, no
credentials, query string, whitespace or control
characters) and is never fetched or opened; uri-only
blocks and `resource_link` refuse for that reason. A
binary `blob` refuses undecoded, a non-text `mimeType`
refuses instead of being relabelled, and empty text /
control characters refuse. A text block is still required
beside image/resource blocks. The assembled prompt is the
stored user message, so `session/load` replay carries the
same labelled context as a text chunk. Audio blocks,
`session/resume` and client filesystem/terminal
capabilities stay unimplemented and unadvertised.

## Multi-tool custom-tool manifests (round 381, parity row 18)

`parse_manifest` in `crates/core/src/custom_tools.rs` now
returns a vector: a single-tool manifest yields one tool, a
manifest whose only top-level key is `tools` yields one per
export, named `<file_stem>_<export>` (OpenCode's
multiple-exports naming), each parsed by the same
`parse_one_manifest` contract (argv, schema, caps, env,
cwd, trust, disabled reason) and carrying an `export`
field. Validation is all-or-nothing per file — mixed keys,
empty/>16 exports, invalid export names, reserved or
over-long composed names, or one invalid entry refuse the
whole file — while `load_dir` applies the combined 64-tool
cap and earlier-definition-wins per tool, so a trusted
collision blocks one export, not its siblings. Registration,
the permission gate, policies and `tools:` disables all key
on the composed name, so CLI, desktop, TUI, serve/attach
and ACP turns inherit multi-tool tools with no surface
change; `run_custom_tool` adds `context.export` and
`BOC_CUSTOM_TOOL_EXPORT` for dispatch, and `boc tools`
JSON/show plus the desktop Settings listing name the
export. Session/agent/message context was still missing
after that round; it landed in round 382, next.

## Custom-tool invocation context (round 382, parity row 18)

`ToolInvocationContext` in `crates/core/src/tools.rs`
(session/message/call/agent identifiers plus the turn
`CancelToken`, which moved there from `agent.rs` and is
re-exported under its original path) rides every
`ToolContext`. The shell/CLI install session + agent
per turn (an ephemeral `--no-save` CLI turn installs
no session ID; TUI/serve/attach/ACP inherit through
the `boc chat` child), `AgentLoop::with_cancel_token`
installs the stop switch, `with_mode` installs the
`build`/`plan` agent default a custom agent name
overrides, and each step assigns the issuing
assistant message a stable ID (`Message::ensure_id`,
`msg_<uuid>`, persisted with the transcript, omitted
from the provider wire, stripped from shares and
sanitized exports, import-normalised) before
`ToolRegistry::execute_call_in_message` adds the
message/call IDs to a per-call context clone — the
registry's stored context is never mutated, so
parallel calls cannot overwrite each other's IDs,
and subagent children inherit none of it.
`run_custom_tool_with_context` validates every
identifier to a bounded printable shape (malformed
drops to `null`, never echoed), writes
`context.sessionID`/`messageID`/`callID`/`agent`/
`abort` plus `BOC_CUSTOM_TOOL_*` env mirrors, refuses
to spawn when already cancelled, and races the stop
switch against the child exactly like the timeout —
`abort` states `host-kills-process` rather than
faking an `AbortSignal` a subprocess cannot receive.
Surfaces that cancel by killing the chat child
(TUI/serve/ACP) can leave a running tool process
behind; that grandchild limit is stated in
`docs/CUSTOM-TOOLS.md`, as is the absence of a
distinct `worktree` field.

## ACP `session/resume` (round 383, parity row 38)

`acp_load` became `acp_attach_stored(state, params,
resume)` in `crates/cli/src/serve.rs`: one strict-param
and trust-check path for both ACP reattach methods, so
they cannot drift — only `sessionId`/`cwd`/`mcpServers`/
`_meta`, non-empty `mcpServers` refused, top-level
non-archived sessions only, stored project folder as
the turn folder with mismatched/vanished folders
refused by name. `session/load` then reads the stored
messages and replays them (`acp_replay_updates`) before
its result; `session/resume` (advertised as
`sessionCapabilities.resume: {}` in `initialize`)
returns an empty update list without reading the
transcript at all, so no history can leak into the
response, and the next prompt's `boc chat --session`
child loads the transcript itself. Error messages name
the method the client actually called. Audio blocks
and client filesystem/terminal capabilities stay
unimplemented and unadvertised, as do ACP
`session/list`/`close`/`fork`/`delete`,
`additionalDirectories` and `systemPrompt` (unknown
fields, refused by name).

## ACP `session/list` (round 384, parity row 38)

`acp_list_sessions` / `acp_list_page` /
`acp_parse_list_params` in `crates/cli/src/serve.rs`
(advertised as `sessionCapabilities.list: {}` in
`initialize`): discovery only over the session store —
no transcript is read, nothing is loaded, resumed,
created or modified, and each entry is `sessionId`,
absolute `cwd`, optional control-stripped capped
`title` and ISO 8601 UTC `updatedAt` (core
`time::format_datetime_utc`), most recent activity
first, 100 per page. The listed set is deliberately
the loadable/resumable set the round-376/383 attach
path accepts — top-level, non-archived, stored folder
absolute and still present; a session with no stored
folder reports the ACP process folder — so an editor
is never offered a session that would refuse on open
(children, archived and gone-folder sessions stay
unlisted, named in `docs/SERVE.md`). Params are strict
(`cwd`/`cursor`/`_meta` only, unknown fields refuse by
name, so the unadvertised `archived` filter refuses
rather than falling back; `null` means omitted); the
`cwd` filter must be an absolute path string, compares
canonically when both folders exist and is otherwise
never opened; the opaque `nextCursor` carries the page
offset plus an FNV fingerprint of the filter, so a
forged or cross-filter cursor is `-32602` un-echoed
(the fingerprint is anti-mixing, not a security token —
a local editor that can list can list everything).
Params refusals are `-32602`, store failures `-32603`.
ACP `session/delete`,
`additionalDirectories`, `systemPrompt`,
`session_info_update`, audio blocks and client
filesystem/terminal capabilities stay unimplemented
and unadvertised.

## ACP `session/close` (round 385, parity row 38)

`acp_parse_close_params` plus a `session/close` arm in
`acp_loop` (`crates/cli/src/serve.rs`, advertised as
`sessionCapabilities.close: {}` in `initialize`):
detach-only. The loop's attached-session map entry is
removed and an empty result returned; the session
store is never touched, so the saved session stays
listable and loadable/resumable and is neither
deleted nor archived — prompting it before
reattaching refuses as an unknown sessionId, exactly
like a session this process never attached. Closing
an unattached, unknown or already-closed session
succeeds (the asked-for end state already holds),
and a close with no id detaches silently as a
notification. Mid-prompt, `acp_client_line` queues
closes in `pending_closes` instead of answering busy:
closing the running session clears any awaited
permission, cancels the turn handle (the chat child
is killed, `stopReason: "cancelled"`), and the loop
detaches and answers the close after the prompt
result, so no session update follows a close answer;
closing a different session detaches only that one
and leaves the turn running. Params are strict
(`sessionId`/`_meta` only, bounded control-free id,
unknown fields refuse by name, malformed values
`-32602` un-echoed) and a malformed close — idle or
mid-prompt — cancels and closes nothing. ACP
`session/delete`, `additionalDirectories`,
`systemPrompt`, audio blocks and client
filesystem/terminal capabilities stay unimplemented
and unadvertised (`session/fork` landed round 386,
below).

## ACP `session/fork` (round 386, parity row 38)

`acp_fork_stored` plus a `session/fork` arm in
`acp_loop` (`crates/cli/src/serve.rs`, advertised as
`sessionCapabilities.fork: {}` in `initialize`):
branch-and-attach. Load/resume/fork now share one
stored-session validation (`acp_stored_session`:
strict `sessionId`/`cwd`/`mcpServers`/`_meta` params,
unknown fields refuse by name, non-empty `mcpServers`
refuses, top-level non-archived sessions only, client
`cwd` must match the stored folder, a gone stored
folder refuses), so the forkable set is exactly what
`session/list` offers and the trust rules cannot
drift. The copy is core `SessionStore::fork`
(transcript, task list, stored summary; never usage,
pin or archive state; shared project/worktree
binding), the source is unchanged, the branch is
inserted into the loop's attached-session map and
only its `sessionId` is returned — no history is
replayed, and prompting the branch needs no
load/resume. Unadvertised `additionalDirectories`,
`systemPrompt`, `configOptions` and `cursorId` refuse
by name (no cursors are announced; forking is at the
latest stored position). A fork arriving mid-prompt
never reaches the handler — `acp_client_line` answers
busy — so a half-written transcript is never copied,
and a refused fork creates nothing. Params refusals
are `-32602`, a store failure while copying `-32603`.
ACP `session/delete`, `additionalDirectories`,
`systemPrompt`, cursor fork points, audio blocks and
client filesystem/terminal capabilities stay
unimplemented and unadvertised.

## Web diff review (round 387, parity row 38)

`session_diff_json` / `run_git_readonly` plus a
`GET /api/sessions/{id}/diff` arm in
`crates/cli/src/serve.rs`, and a Diff button/panel in the
inline web UI: read-only review of the open session's
folder. The folder comes from the stored session (server
folder when it has none; a gone stored folder refuses
409), and the route takes no query parameters at all —
a `?path=` refuses 400 by name, so no client-supplied
path can traverse or widen the review. Git runs
argv-fixed, no shell, hardened like core's `git_diff`
tool (`--no-pager`, `-c core.fsmonitor=false`,
`GIT_OPTIONAL_LOCKS=0`, `GIT_TERMINAL_PROMPT=0`,
`--no-ext-diff --no-textconv` so repo config cannot
execute a diff driver/textconv filter), pathspec always
`-- .` so a session folder inside a larger repo cannot
see outside it, output drained-but-capped (16 KiB
status/stat, 64 KiB per diff, `truncated` named), and a
command outliving 10 s is killed. The payload is
status/stat/unstaged+staged diff plus `is_git`/`clean`;
untracked files list in status only, their contents are
never read, and a non-git folder is `is_git: false`, not
an error. The panel renders every line as `textContent`
(file contents cannot inject markup), hides when another
session opens, and refreshes after a turn if left open.
ACP `session/delete` was re-checked against the
documented ACP/OpenCode shape (`{sessionId}`, empty
result, missing succeeds, active prompt ends like
cancel) and stays unadvertised: that shape has no
confirmation field, and every other delete path here is
confirm-gated (HTTP `confirm: true`, CLI preview +
`--yes`, desktop dialog), so an unconfirmable
irreversible delete is not added. Web terminal/settings,
a packaged IDE extension, hosted/TLS mode and a built-in
browser stay unimplemented.

## Web settings, read-only (round 388, parity row 38)

`settings_json` / `safe_settings_label` plus a
`GET /api/settings` arm in `crates/cli/src/serve.rs`, and
a Settings button/panel in the inline web UI: a
read-only summary of how the local server is configured.
The payload is an allowlist built field by field —
`AppConfig`, provider entries and MCP entries are never
serialized — so literal API keys, base URLs that may
carry a token, headers, MCP urls/commands/args/env, the
update URL, the config directory and the auth token
cannot appear, including by a future field being added
to those structs. What is shown: bind/loopback/auth and
the server folder `/api/status` already names, the
configured `config.json` defaults (default/small model,
default agent, labelled as configured; a turn still
resolves merged config in the chat child), provider
counts with configured ids, MCP ids with enabled state,
agent counts, the project-hooks/project-custom-tools
opt-ins reported and never flipped over HTTP, and the
web-surface limits (diff/settings read-only, no
terminal, no hosted share). A configured label that is
not a bounded, control-free string (the shape of a
pasted secret) drops to `null`; an unreadable config
reads `config_readable: false` rather than
empty-but-measured settings. The route takes no query
parameters (`?section=` refuses 400 by name), wrong
methods get 405 — there is no settings edit route at
all — and asking changes nothing on disk. The panel
renders every value as `textContent` and carries no
edit control; editing stays in the desktop Settings /
`boc config` surfaces. A web terminal is still not
added (spawning a shell is not read-only), TUI MCP `@`
resources / attach picker and a distinct custom-tool
`worktree` field remain documented gaps on their rows,
and ACP `session/delete`, `additionalDirectories`,
`systemPrompt`, cursor fork points, audio blocks and
client filesystem/terminal capabilities stay
unimplemented and unadvertised.

## Custom-tool `worktree` context (round 389, parity row 18)

`context_worktree` in `crates/core/src/custom_tools.rs`
derives the distinct `context.worktree` beside
`context.directory` in `run_custom_tool_with_context`:
a pure filesystem walk from the canonical session
folder to the nearest ancestor with a valid `.git`
marker (directory containing `HEAD`, or a bounded
`gitdir:` file — linked worktree/submodule — whose
target contains `HEAD`), so a subdirectory session
names its checkout root and a linked checkout names
itself, never the main checkout. Git is never spawned
(no repo config, hook, filter or fsmonitor can run to
answer a context question) and `GIT_DIR`/`GIT_WORK_TREE`
are not consulted; no marker, a bare repo, a directory
inside `.git`, or a malformed marker (which stops the
walk rather than claiming a parent repo) reports
`null`. The marker file is read only after metadata
proves a regular file, bounded to 4 KiB, contents
never echoed. `BOC_CUSTOM_TOOL_WORKTREE` mirrors the
value, and every absent context mirror (worktree,
session/message/call/agent, export) is explicitly
removed from the child environment so a manifest
declaring the name in `env` cannot spoof a host value.
`boc tools show` (text + `--json`), help and desktop
Settings → Project context name the pair without
executing anything. A web terminal (spawning a shell),
ACP `additionalDirectories`/`systemPrompt` (widening
editor-client trust), TUI MCP `@` resources / attach
picker, and ACP `session/delete` (no confirmation
field) stay unimplemented/unadvertised; share links
were not expanded.

## ACP `additionalDirectories` inside the session folder (round 390, parity row 38)

`acp_validate_additional_directories` in
`crates/cli/src/serve.rs` is the one validator behind
`session/new` (via the new strict
`acp_parse_new_params`), `session/load`,
`session/resume` and `session/fork` (via the shared
`acp_stored_session`, validated against the stored
folder the turn will run in, before load attaches or
fork copies). At most 16 entries
(`MAX_ACP_ADDITIONAL_DIRS`), each a bounded,
control-free absolute path string naming an existing
directory whose canonical form is the session folder
or inside it — canonicalization on both sides is what
makes a symlink inside the folder pointing out of it,
and a `..` escape, refuse as outside roots instead of
passing a lexical prefix check. Duplicates collapse;
empty/`null`/omitted mean none. Because every
accepted root is already inside the turn's folder,
acceptance needs no extra state, grant or persisted
binding — the sessions map still holds only the cwd,
and a client re-supplies the list on
load/resume/fork. Refusals are `-32602` by index with
the value un-echoed, and a refused `session/new`
creates nothing. `session/new` params are strict
like the stored-session methods (only
`cwd`/`mcpServers`/`additionalDirectories`/`_meta`),
so `systemPrompt`/`configOptions` refuse by name and
a non-array `mcpServers` no longer slips through
ignored. A web terminal (spawning a shell), TUI MCP
`@` resources / attach picker, ACP `systemPrompt`
(changing what a turn obeys), an outside-folder
additional root, and ACP `session/delete` (no
confirmation field) stay unimplemented/unadvertised;
share links were not expanded.

## TUI attach picker (round 391, parity row 36)

`Overlay::Attach` in `crates/cli/src/tui.rs` is a pure
state-machine overlay over the existing round-380
project-file snapshot (`attach_items` reuses the `@` menu
file ranking, uncapped; the renderer windows it). Pending
attachments live on `App` (cap `MAX_ATTACHED_FILES` from
core, the `chat --file` cap) and are captured into
`QueuedPrompt.attachments` at submit/queue time beside
session/mode/agent/model; `chat_args_for` emits them as
`--file=<path>` (inline form, so a dash-leading path stays
a value) before the provider/model positionals. The picker
reads nothing — core `attach_files` in the turn child is
the one validator (turn-root confinement via
`ToolContext::resolve`, text caps, image sniffing and
configured limits, refusal before storage/contact), so
there is no second attach pipeline and the Experiential
Labs guards are the one-shot CLI's. Root honesty: `App`
tracks the canonical launch folder and the open session's
canonical bound folder (`open_session`); the picker
refuses when they differ, because `--file` resolves
against the session root while the snapshot lists the
launch folder. Session switches in the runner drop staged
files with the drop named; `/queue edit` merges a queued
prompt's files back with the staged set (deduplicated,
overflow named). A web terminal (spawning a shell), TUI
MCP `@` resources (connecting servers to list), ACP
`systemPrompt` (changing what a turn obeys), and ACP
`session/delete` (no confirmation field) stay
unimplemented/unadvertised; share links were not expanded.

## TUI MCP resource picker (round 392, parity rows 36/11)

MCP resources are deliberately not in the TUI `@` menu:
listing them connects to (stdio: spawns) every enabled
server, so that must never happen on startup or on typing
`@`. `Overlay::Resources` in `crates/cli/src/tui.rs` opens
only on the explicit Ctrl+R / bare `/resources` ask, which
returns `Action::LoadResources`; the runner spawns this
same binary as `boc mcp resources --json --timeout 15` on
a thread (fixed argv, no shell, stdin null, stderr never
echoed raw) and applies the JSON listing when it lands,
even if the picker was closed meanwhile. The new CLI verb
(`McpArgs::Resources` in `crates/cli/src/main.rs`) is the
one listing pipeline for TUI and scripts: unnamed it
connects enabled, policy-allowed installed servers in
parallel through `installed_mcp_client` (the chat/check
client, so token/headers/timeouts and the Experiential
Labs guards are unchanged) for initialize plus
`resources/list` / `resources/templates/list` only, then
shutdown; disabled, policy-denied and problem servers are
named skipped and never contacted, and a named one
refuses before contact. No resource is read and nothing
reaches a model. Unlike `mcp check` (names only), the
explicit listing returns URIs to the local user who asked,
each with `attachable` computed by round-tripping
`@server:uri` through core's `parse_resource_mentions`;
the TUI re-verifies attachability against the same parser
before insertion, caps rows at `MAX_RESOURCE_ROWS` (500,
truncation named), cleans server-supplied display text,
and Enter inserts the token text only — the turn child
fetches it through the existing round-248 live-list
validation. A web terminal (spawning a shell), ACP
`systemPrompt` (changing what a turn obeys), ACP cursor
fork points / audio blocks / client filesystem-terminal
capabilities (no trust-safe shape here), and ACP
`session/delete` (no confirmation field) stay
unimplemented/unadvertised; share links were not expanded.

## Web session search, read-only (round 393, parity row 38)

`search_json` / `clean_search_text` plus a
`POST /api/sessions/search` arm in
`crates/cli/src/serve.rs`, and a search box/results in
the inline web UI sidebar: core's `SessionStore::search`
(titles, project/branch/agent labels, message bodies
incl. tool-call names/arguments; stored system
messages excluded by core) projected field by field
for the token holder, who could already read every
session a hit can name — search widens nothing, it
only saves opening sessions one by one. The query
rides in the JSON body, never the URL: no query
parameters at all (`?query=` refuses 400 by name), a
200-character cap with control characters refused, the
query never echoed (refusals included), unknown fields
refused by name, `limit` an integer 1–50, wrong
methods 405 (`search` is a reserved segment matched
before the session-id arm, so it is never a lookup or
a delete target), token required like every `/api/`
call. Hits carry no `project_path`; titles/snippets
are control-stripped and character-capped
(`clean_search_text`) and render as `textContent`;
archived hits are flagged, subagent-child hits keep
core's parent/agent labels and open the parent. The
page searches only on the explicit Search/Enter ask,
never per keystroke, and Clear restores the list;
asking changes nothing in the store and runs no turn,
so the Experiential Labs guards are untouched. A web
terminal (a shell bypasses the turn permission gate),
ACP `systemPrompt` (changing what a turn obeys), ACP
cursor fork points / audio blocks / client
filesystem-terminal capabilities (no trust-safe shape
here), and ACP `session/delete` (no confirmation
field) stay unimplemented/unadvertised; share links
were not expanded.

## Web task list, read-only (round 394, parity row 38)

`todos_json` plus a `GET /api/sessions/{id}/todos` arm
in `crates/cli/src/serve.rs`, and a Tasks button/panel
in the inline web UI: the session's stored checklist
(core `todos`, persisted per session by `todo_write`)
projected field by field — id, content, status,
priority, counts by status over the whole stored
list — for the token holder, who could already read
the transcript it summarises, so it widens nothing.
No query parameters (a `?status=` selector refuses 400
by name), GET-only with wrong methods 405 (there is
no edit route; rewriting the plan is the agent's
`todo_write` act inside a turn), token required like
every `/api/` call, and an unknown session is a 404
rather than an empty list posing as measured (core's
`get_todos` alone cannot tell the two apart, so the
route checks `detail` first), while a session with no
list yet is an honest empty. Stored id/content are
control-stripped and character-capped on the way out
(`clean_search_text`, core's own caps), items cap at
core's `MAX_TODOS` with `truncated` naming a longer
stored list, and the panel renders every item as
`textContent`, hides on session switch, and refreshes
after a turn if left open; asking changes nothing and
runs no turn, so the Experiential Labs guards are
untouched, and settings name `todos_read_only` in the
web surface. A web terminal (a shell bypasses the
turn permission gate), ACP `systemPrompt` (changing
what a turn obeys), ACP cursor fork points / audio
blocks / client filesystem-terminal capabilities (no
trust-safe shape here), and ACP `session/delete` (no
confirmation field) stay unimplemented/unadvertised;
share links were not expanded.

## Web session usage, read-only (round 395, parity row 38)

`usage_json` plus a `GET /api/sessions/{id}/usage` arm in
`crates/cli/src/serve.rs`, and a Usage button/panel in the
inline web page. The payload is the open session's
provider-reported token usage (core `usage`, recorded per
provider step against the session; `list_usage(Some(id))`
scope — a parent includes its subagent steps, a child
shows its attributed subset — aggregated by core
`summarize`) projected field by field: totals (calls,
prompt/completion/total, cache/reasoning split with
reported-call counts, cost, unknown-pricing calls),
per-model and per-kind breakdowns, recent calls. For the
token holder, who could already run turns in that session
and read its transcript, so it widens nothing. No query
parameters (a `?model=` selector refuses 400 by name),
GET-only with wrong methods 405 (there is no edit/reset
route; recorded usage is accounting history), token
required like every `/api/` call, and an unknown session
is a 404 rather than zero totals posing as measured (the
route checks `detail` first), while a session whose
provider reported nothing is an honest zero and the note
says so. Cost sums only known-pricing calls with
`unknown_cost_calls` naming the rest, and a stored
non-finite/negative cost is normalised to unknown before
aggregation, so no invented or corrupt price rides into a
total. Preset/model/kind labels are control-stripped and
character-capped on the way out (`clean_search_text`),
child-session attribution ids are not selected,
breakdown/recent rows cap (50/20) with truncation named
while totals cover every record, and the panel renders
every line as `textContent`, hides on session switch, and
refreshes after a turn if left open; asking changes
nothing and runs no turn, so the Experiential Labs guards
are untouched, and settings name `usage_read_only` in the
web surface. A web terminal (a shell bypasses the turn
permission gate), ACP `systemPrompt` (changing what a
turn obeys), ACP cursor fork points / audio blocks /
client filesystem-terminal capabilities (no trust-safe
shape here), and ACP `session/delete` (no confirmation
field) stay unimplemented/unadvertised; share links were
not expanded.


## Web child-session list, read-only (round 396, parity rows 38/3)

`children_json` plus a `GET /api/sessions/{id}/children`
arm in `crates/cli/src/serve.rs`, and a Children
button/panel in the inline web page. The payload is the
open session's stored subagent children (core
`list_children`, oldest first — sibling order) projected
field by field as metadata only: id, title, agent,
parent link, message count, timestamps, pinned/archived
flags. For the token holder, who could already read the
parent transcript and every child a search hit names, so
it widens nothing. No query parameters (a `?agent=`
selector refuses 400 by name), GET-only with wrong
methods 405 (there is no create/rename/delete route; the
known-path fallback names `children` so wrong methods
are 405, not 404), token required like every `/api/`
call, and an unknown session is a 404 rather than an
empty list posing as measured (the route checks the
stored session first), while no subagents yet is an
honest empty and a child asked for its own children is
an honest empty with `parent_is_child` naming the
depth-one rule. `project_path` and worktree fields are
not selected and transcript bodies are not in the list
payload; title/agent labels are control-stripped and
character-capped on the way out (`clean_search_text`),
rows cap at 100 with truncation named while count and
total messages cover every stored child. The panel
renders every line as `textContent`, hides on session
switch, and refreshes after a turn if left open; viewing
a child fetches the existing session route and renders
its stored messages inside the panel only (first 100,
each capped, system messages counted not shown, tool
calls by name) without ever changing `currentSession`,
so the composer keeps targeting the parent and
continue-in-place stays unbuilt — children inspect/fork
only, as on desktop. Asking changes nothing and runs no
turn, so the Experiential Labs guards are untouched,
settings name `children_read_only` in the web surface,
and help names the read-only Children list. A web
terminal (a shell bypasses the turn permission gate),
ACP `systemPrompt` (changing what a turn obeys), ACP
cursor fork points / audio blocks / client
filesystem-terminal capabilities (no trust-safe shape
here), and ACP `session/delete` (no confirmation field)
stay unimplemented/unadvertised; share links were not
expanded.

## Web session summary, read-only (round 397, parity row 38)

`summary_json` plus a `GET /api/sessions/{id}/summary`
arm in `crates/cli/src/serve.rs`, and a Summary
button/panel in the inline web page. The payload is the
open session's stored on-demand summary (core
`session_summary`, round 270 — the text
`boc sessions summarize --show` prints) projected field
by field: text, model, covered message count, current
message count, `stale` when the two differ (the CLI's
own rule), generation timestamp, truncation named. For
the token holder, who could already read every message
the summary describes, so it widens nothing. Showing it
contacts no model and spends nothing: there is no
generate route, because generating is an explicit,
provider-spending job that stays in the desktop /
`boc sessions summarize` and must never become a side
effect of opening a panel, and no edit/delete route
either. No query parameters (a `?generate=` selector
refuses 400 by name), GET-only with wrong methods 405
(the known-path fallback names `summary` so wrong
methods are 405, not 404), token required like every
`/api/` call, and an unknown session is a 404 rather
than an empty summary posing as measured, while a
session never summarized is an honest empty that says
how one is made. `project_path` is not selected; text
and model label are control-stripped and
character-capped on the way out (`clean_summary_text`
keeps paragraph breaks, caps at core's own 4000), and
out-of-range stored counts/timestamps clamp to zero.
The panel renders the text as `textContent`, hides on
session switch, and refreshes after a turn if left
open, so a summary that just went stale says so.
Asking changes nothing and runs no turn, so the
Experiential Labs guards are untouched, settings name
`summary_read_only` in the web surface, and help names
the read-only Summary view. A web terminal (a shell
bypasses the turn permission gate), ACP `systemPrompt`
(changing what a turn obeys), ACP cursor fork points /
audio blocks / client filesystem-terminal capabilities
(no trust-safe shape here), and ACP `session/delete`
(no confirmation field) stay
unimplemented/unadvertised; share links were not
expanded.

## Web custom-command list, read-only (round 398, parity rows 38/4)

`commands_json` plus a `GET /api/sessions/{id}/commands`
arm in `crates/cli/src/serve.rs`, and a Commands
button/panel in the inline web page. The payload is the
custom commands a turn in the open session would expand
(core `discover_commands` over the session's stored
folder — the same catalog the chat bridge resolves
`/name` against) projected field by field: name,
invocation, description, argument hint, mode, agent,
subtask, model/variant, source, plugin, warning count.
Command `body` templates and `source_path`s are never
selected, warning/load-error text is counted not echoed,
labels are control-stripped and character-capped, and
rows cap at 100 with truncation named while the count
covers every command discovery found. The folder comes
from the stored session, never the client: no query
parameters (a `?path=` selector refuses 400 by name),
GET-only with wrong methods 405 (the known-path fallback
names `commands`; there is no create/edit/delete/expand
route, because expanding is what sending the invocation
in a turn does, through the permission gate), token
required like every `/api/` call, an unknown session is
a 404 rather than an empty list posing as measured, a
stored folder that no longer exists refuses 409 rather
than listing another folder's commands, and a folder
with no commands is an honest empty. Listing executes
nothing and connects to nothing — MCP prompt commands
are deliberately unlisted, because discovering them
would mean connecting to servers just to draw a panel.
The panel renders every label as `textContent`, hides on
session switch, refreshes after a turn if left open, and
choosing a row only fills the composer and focuses it:
it never sends. Asking changes nothing and runs no
turn, so the Experiential Labs guards are untouched,
settings name `commands_read_only` in the web surface,
and help names the read-only Commands list. A web
terminal (a shell bypasses the turn permission gate),
ACP `systemPrompt` (changing what a turn obeys), ACP
cursor fork points / audio blocks / client
filesystem-terminal capabilities (no trust-safe shape
here), and ACP `session/delete` (no confirmation field)
stay unimplemented/unadvertised; share links were not
expanded.

## Web custom-tool list, read-only (round 399, parity rows 38/18)

`tools_json` plus a `GET /api/sessions/{id}/tools`
arm in `crates/cli/src/serve.rs`, and a Tools
button/panel in the inline web page. The payload is
the code-defined custom tools a turn in the open
session would be offered (core
`discover_custom_tools` over the session's stored
folder, with the project-tools opt-in resolved from
config + env exactly as one-shot chat resolves it —
serve turns pass neither `--enable-project-tools` nor
`--no-custom-tools`, so the enabled state shown is
the state a turn here gets) projected field by
field: name, export, description, argument
names/types/required-ness, source, trusted, enabled,
timeout/output caps, warning count. The fixed
`command` argv, inherited env names, manifest `cwd`
and `source_path`s are never selected, argument
defaults/enums/patterns are not shown,
warning/load-error text is counted not echoed,
labels are control-stripped and character-capped,
and rows cap at 100 with truncation named while the
count covers every tool discovery found. The folder
comes from the stored session, never the client: no
query parameters (a `?enable=` selector refuses 400
by name), GET-only with wrong methods 405 (the
known-path fallback names `tools`; there is no run
route, because a call is a turn's through the
permission gate, and no enable route, because
flipping the project-tools opt-in over HTTP would
widen trust — it stays in desktop Settings /
`boc config` / env), token required like every
`/api/` call, an unknown session is a 404 rather
than an empty list posing as measured, a stored
folder that no longer exists refuses 409 rather
than listing another folder's tools, a folder with
no custom tools is an honest empty, and an
unreadable config reads `config_readable: false`
with project tools shown disabled. Listing executes
nothing. The panel renders every label as
`textContent`, hides on session switch, refreshes
after a turn if left open, and carries no run or
enable control anywhere. Asking changes nothing and
runs no turn, so the Experiential Labs guards are
untouched, settings name `tools_read_only` in the
web surface, and help names the read-only Tools
list. A web terminal (a shell bypasses the turn
permission gate), ACP `systemPrompt` (changing what
a turn obeys), ACP cursor fork points / audio
blocks / client filesystem-terminal capabilities
(no trust-safe shape here), and ACP
`session/delete` (no confirmation field) stay
unimplemented/unadvertised; share links were not
expanded.

## Web skill list, read-only (round 400, parity rows 38/20)

`skills_json` plus a `GET /api/sessions/{id}/skills` arm in
`crates/cli/src/serve.rs`, and a Skills button/panel in the inline web
page. The payload is the skills a turn in the open session would be
offered (core `discover_skills_with_configured` over the session's
stored folder, configured `skills` directories from merged config,
`skill.use` policy denies removed exactly as one-shot chat removes
them before the index is built) projected field by field: name,
description, source, plugin, license/compatibility, resource count,
warning count. Skill bodies, sibling resource names, frontmatter
`allowed-tools` text, `source_path` and `base_dir` are never selected,
warning/load-error/merged-config text is counted not echoed, policy-
denied skills are counted never named, labels are control-stripped and
character-capped, and rows cap at 100 with truncation named while the
count covers every offered skill. The folder comes from the stored
session, never the client: no query parameters (a `?load=` selector
refuses 400 by name), GET-only with wrong methods 405 (the known-path
fallback names `skills`; there is no load route, because pulling a
body in is a turn's `load_skill` call through the permission gate, and
no install/edit/delete route), token required like every `/api/` call,
an unknown session is a 404 rather than an empty list posing as
measured, a stored folder that no longer exists refuses 409 rather
than listing another folder's skills, a folder with no skills is an
honest empty, and an unreadable app config refuses 409 rather than
listing without configured directories and policy denies resolved.
Listing loads nothing into any context and executes nothing. The panel
renders every label as `textContent`, hides on session switch,
refreshes after a turn if left open, and carries no load control
anywhere. Asking changes nothing and runs no turn, so the Experiential
Labs guards are untouched, settings name `skills_read_only` in the web
surface, and help names the read-only Skills list. A web terminal (a
shell bypasses the turn permission gate), ACP `systemPrompt` (changing
what a turn obeys), ACP cursor fork points / audio blocks / client
filesystem-terminal capabilities (no trust-safe shape here), and ACP
`session/delete` (no confirmation field) stay
unimplemented/unadvertised; share links were not expanded.

## Web session agent list + picker, read-only (round 401, parity rows 38/2)

`session_agents_json` plus a `GET /api/sessions/{id}/agents` arm in
`crates/cli/src/serve.rs`, an Agents button/panel in the inline web
page, and the composer picker rebuilt from that payload on session
switch. The payload is the agents a turn in the open session would
resolve (core `discover_agents` over the session's stored folder,
`effective_agents`, merged `default_agent` resolved by
`resolve_default_agent` exactly as one-shot chat) projected field by
field: name, description, kind, source, model/variant/color labels,
hidden/disabled/overrides-built-in/usable-as-primary/subagent/default
flags, warning count, plus the resolved default with
configured/applied/warning/error flags. Agent prompts, `source_path`,
permission patterns, tool toggles and model options are never
selected, warning/load-error/merged-config text is counted or flagged
not echoed, labels are control-stripped and character-capped
(model/variant labels with whitespace/control drop to null), and rows
cap at 100 with truncation named while the count covers every
effective agent. The folder comes from the stored session, never the
client: no query parameters (a `?prompt=` selector refuses 400 by
name), GET-only with wrong methods 405 (the known-path fallback names
`agents`; there is no create/edit/delete route, because choosing an
agent only sets the picker and a turn resolves it through the chat
bridge), token required like every `/api/` call, an unknown session
is a 404 rather than an empty list posing as measured, a stored
folder that no longer exists refuses 409 rather than listing another
folder's agents, and an unreadable app config refuses 409 rather than
labelling a default it cannot resolve; a disabled build/plan override
still lists with no default named and the error flagged. The picker
offers only visible, enabled, primary-usable agents (the boot list
from `GET /api/agents` carries the same usable flags), its default
option names the resolved default, and a selection absent in the new
session resets to default. The panel renders every label as
`textContent`, hides on session switch, refreshes after a turn if
left open, and its only action puts a usable primary agent in the
picker — it never sends. Asking changes nothing and runs no turn, so
the Experiential Labs guards are untouched, settings name
`agents_read_only` in the web surface, and help names the read-only
Agents list. A web terminal (a shell bypasses the turn permission
gate), ACP `systemPrompt` (changing what a turn obeys), ACP outside
`additionalDirectories` (widening what an editor client can make a
turn read), ACP cursor fork points / audio blocks / client
filesystem-terminal capabilities (no trust-safe shape here), and ACP
`session/delete` (no confirmation field) stay
unimplemented/unadvertised; share links were not expanded.

## Web session MCP list, read-only (round 402, parity rows 38/10)

`session_mcp_json` plus a `GET /api/sessions/{id}/mcp` arm in
`crates/cli/src/serve.rs` and an MCP button/panel in the inline web
page. The payload is the MCP servers a turn in the open session
would be configured with (core `installed_servers_with_trusted`
over the merged config for the session's stored folder — user
`config.json`/`mcp.json` plus trusted OpenCode layers, project
config cannot add a server, `mcp.use` policy denies removed
exactly as one-shot chat) projected field by field: id, transport,
source, also-trusted/catalog, enabled/connectable/problem flags,
auth shape, arg/env/header counts, timeout,
protocol/codemode/pool labels and note count, plus
enabled/disabled/problem/policy-denied counts. URLs, commands,
args, env and header names/values, OAuth registration fields and
`cwd` are never selected; transport/protocol/auth are allowlisted
labels (unrecognized reads unknown/null, never echoed), the
structural problem is a flag never its text, policy-denied servers
are counted never named, and merged-config warning text is counted
not echoed. The folder comes from the stored session, never the
client: no query parameters (a `?connect=` selector refuses 400 by
name), GET-only with wrong methods 405 (the known-path fallback
names `mcp`; there is no connect/enable/auth/delete route, because
connecting is a turn's job through the permission gate and
enabling/sign-in stay in `boc mcp` / desktop), token required like
every `/api/` call, an unknown session is a 404 rather than an
empty list posing as measured, a stored folder that no longer
exists refuses 409 rather than listing another folder's servers,
and an unreadable app config or installed-server list refuses 409
rather than a partial set. Listing connects to nothing, spawns no
stdio child and starts no OAuth sign-in; `connectable` is the
structural check only, never a liveness claim. The panel renders
every label as `textContent`, hides on session switch, refreshes
after a turn if left open, and has no connect/enable/sign-in
control. Asking changes nothing and runs no turn, so the
Experiential Labs guards are untouched, settings name
`mcp_read_only` in the web surface, and help names the read-only
MCP list. A web terminal (a shell bypasses the turn permission
gate), ACP `systemPrompt` (changing what a turn obeys), ACP outside
`additionalDirectories` (widening what an editor client can make a
turn read), ACP cursor fork points / audio blocks / client
filesystem-terminal capabilities (no trust-safe shape here), and ACP
`session/delete` (no confirmation field) stay
unimplemented/unadvertised; share links were not expanded.

## Web session LSP list, read-only (round 403, parity rows 38/16)

`GET /api/sessions/{id}/lsp` (token required) returns the language
servers a turn in the open session could use, resolved exactly as the
chat bridge resolves them: merged `lsp` config over the session's
stored folder (trusted/user layers may enable and define
`command`/`env`/`initialization`/`extensions`; project config may
only disable, because a server command is code execution), projected
field by field as metadata only — id, built-in/custom, binary label,
extensions (capped, with the full count), enabled/usable/detected/
installed/override-problem flags, configured-command/env/
initialization presence — plus configured-enabled/any-enabled and
enabled/disabled/custom/incomplete/detected/installed counts.
Commands, arguments, env names and values, initialization options,
env-override values and found binary paths are never selected; an
unresolvable override is a flag, never its text, and merged-config
warning text is counted not echoed. The folder comes from the stored
session, never the client: no query parameters (a `?run=` selector
refuses 400 by name), GET-only with wrong methods 405 (there is no
run/enable/install/delete route, because running a server is a turn's
`lsp_diagnostics`/`lsp` tool call through the permission gate or the
explicit `boc lsp`, and enabling stays in config), token required like
every `/api/` call, an unknown session is a 404 rather than an empty
list posing as measured, a stored folder that no longer exists
refuses 409 rather than listing another folder's servers, and an
unreadable app config refuses 409 rather than a partial set. Listing
spawns nothing, downloads nothing and runs no diagnostics;
`installed` is the same PATH/presence check `boc lsp` computes
availability from and `detected` is core
`detect_project_servers`' extension/marker scan — neither contacted a
server, so neither is a liveness claim. The panel renders every label
as `textContent`, hides on session switch, refreshes after a turn if
left open, and has no run/enable/install control. Asking changes
nothing and runs no turn, so the Experiential Labs guards are
untouched, settings name `lsp_read_only` in the web surface, and help
names the read-only LSP list. A web terminal (a shell bypasses the
turn permission gate), ACP `systemPrompt` (changing what a turn
obeys), ACP outside `additionalDirectories` (widening what an editor
client can make a turn read), ACP cursor fork points / audio blocks /
client filesystem-terminal capabilities (no trust-safe shape here),
and ACP `session/delete` (no confirmation field) stay
unimplemented/unadvertised; share links were not expanded.

## Web session formatter list, read-only (round 404, parity rows 38/17)

`GET /api/sessions/{id}/formatters` (token required) returns the
formatters a turn in the open session would try after
`write_file`/`edit_file`/`apply_patch`, resolved exactly as the
chat bridge resolves them: core `discover_formatters` over the
session's stored folder (trusted/user/global layers may enable and
define `command`/`environment`/`extensions`; project config is
tighten-only and may only disable, because a formatter command is
code execution), projected field by field as metadata only — name,
built-in/custom, source layer category, extensions (capped, with
the full count), disabled/runnable/eligible flags, requirement and
mode labels, command/environment presence counts — plus
enabled/enabled-by/disabled-by and built-in/custom/disabled/
runnable/eligible/incomplete/stdin-stdout/warning counts. The
program, arguments, env names and values and warning text are
never selected; source/enabled-by labels are mapped to layer
categories so no path-shaped text rides. The folder comes from the
stored session, never the client: no query parameters (a `?run=`
selector refuses 400 by name), GET-only with wrong methods 405
(there is no run/enable/edit/delete route, because running a
formatter is a turn's write/edit through the permission gate and
enabling stays in user/global config), token required like every
`/api/` call, an unknown session is a 404 rather than an empty
list posing as measured, a stored folder that no longer exists
refuses 409 rather than listing another folder's formatters, and
an unreadable app config refuses 409 rather than a partial set.
Listing runs and probes nothing — no formatter executes, the `air`
identity probe does not run, and no executable or project-
requirement presence is checked — so `eligible` (enabled overall,
not disabled, runnable shape) is a config-state claim only, never
that a format would start or succeed. The panel renders every
label as `textContent`, hides on session switch, refreshes after a
turn if left open, and has no run/enable/edit control. Asking
changes nothing and runs no turn, so the Experiential Labs guards
are untouched, settings name `formatters_read_only` in the web
surface, and help names the read-only Formatters list. A web
terminal (a shell bypasses the turn permission gate), ACP
`systemPrompt` (changing what a turn obeys), ACP outside
`additionalDirectories` (widening what an editor client can make a
turn read), ACP cursor fork points / audio blocks / client
filesystem-terminal capabilities (no trust-safe shape here), and
ACP `session/delete` (no confirmation field) stay
unimplemented/unadvertised; share links were not expanded.

## Web session hook list, read-only (round 405, parity rows 38/19)

`GET /api/sessions/{id}/hooks` (token required) returns the
hooks a turn in the open session would run, resolved exactly as
the chat bridge resolves them: core `discover_hooks` over the
session's stored folder (user hooks from the config dir always
on; project `.boc/hooks.json` hooks only with the persisted
`enable_project_hooks` opt-in or the
`BOC_ENABLE_PROJECT_HOOKS` env override, because a hook command
is arbitrary shell code), projected field by field as metadata
only — event, matcher (cleaned/capped, with its alternative
count), source category, enabled state, timeout — plus
project-hooks-enabled and enabled/disabled/user/project/
per-event/load-error/warning counts. The command, the source
path and load-error/warning text are never selected; the
disabled reason is a category, never its text. The folder comes
from the stored session, never the client: no query parameters
(a `?run=`/`?enable=` selector refuses 400 by name), GET-only
with wrong methods 405 (there is no run/enable/edit/delete
route, because running a hook is a turn's lifecycle through the
permission gate — which hooks never bypass — and flipping the
project-hooks opt-in over HTTP would widen trust, so it stays in
desktop Settings / config / env), token required like every
`/api/` call, an unknown session is a 404 rather than an empty
list posing as measured (an honestly empty catalog answers with
its zero counts), a stored folder that no longer exists refuses
409 rather than listing another folder's hooks, and an
unreadable app config refuses 409 rather than guessing the
opt-in. Listing runs nothing. The panel renders every label as
`textContent`, hides on session switch, refreshes after a turn
if left open, names disabled project hooks as opt-in-needed,
and has no run/enable/edit control. Asking changes nothing and
runs no turn, so the Experiential Labs guards are untouched,
settings name `hooks_read_only` in the web surface, and help
names the read-only Hooks list. A web terminal (a shell
bypasses the turn permission gate), ACP `systemPrompt`
(changing what a turn obeys), ACP outside
`additionalDirectories` (widening what an editor client can
make a turn read), ACP cursor fork points / audio blocks /
client filesystem-terminal capabilities (no trust-safe shape
here), and ACP `session/delete` (no confirmation field) stay
unimplemented/unadvertised; share links were not expanded.

## Web session instruction list, read-only (round 406, parity rows 38/42)

`GET /api/sessions/{id}/instructions` (token required) returns the
instruction files a turn in the open session would load into its
system prompt, resolved exactly as the chat bridge resolves them:
core `load_instructions_with_configured` over the session's stored
folder plus the merged config `instructions` entries (user, ancestor
and project `AGENTS.md`/`CLAUDE.md` chain, then configured files in
listed order, under core's per-file and total char budgets; the web
turn never passes `--no-instructions`), projected field by field as
metadata only — file name (basename, cleaned/capped), kind, scope,
source layer category, original/loaded chars, truncated flag, in
load order — plus per-scope, configured-entry, truncated, total-char,
load-error and merged-warning counts. File content, full paths,
configured entry text and load-error/warning text are never selected
(counted only). The folder comes from the stored session, never the
client: no query parameters (a `?show=` selector refuses 400 by
name), GET-only with wrong methods 405 (there is no
show/edit/delete/init route, because reading a body stays
`boc instructions show` on the user's own terminal and writing one
stays `boc init`), token required like every `/api/` call, an unknown
session is a 404 rather than an empty list posing as measured (an
honestly empty catalog answers with its zero counts), a stored folder
that no longer exists refuses 409 rather than listing another
folder's instructions, and an unreadable app config refuses 409
rather than a partial set. Listing reads the same files a turn would
load (core's loader, symlinks skipped, caps applied) but adds
nothing to any context, sends nothing to any model and runs nothing;
instruction files still cannot grant tool permissions or override
plan mode. The panel renders every label as `textContent`, hides on
session switch, refreshes after a turn if left open, names truncated
files, and has no show/edit/init control. Asking changes nothing and
runs no turn, so the Experiential Labs guards are untouched,
settings name `instructions_read_only` in the web surface, and help
names the read-only Instructions list. A web terminal (a shell
bypasses the turn permission gate), ACP `systemPrompt` (changing what
a turn obeys), ACP outside `additionalDirectories` (widening what an
editor client can make a turn read), ACP cursor fork points / audio
blocks / client filesystem-terminal capabilities (no trust-safe shape
here), and ACP `session/delete` (no confirmation field) stay
unimplemented/unadvertised; share links were not expanded.

## Web session provider list, read-only (round 410, parity rows 38/7/9)

`GET /api/sessions/{id}/providers` (token required) returns the
providers and models a turn in the open session would resolve,
merged config over the session's stored folder (trusted/user layers
only; project config cannot add a provider or redirect the
default/small model — exactly the chat bridge's resolution),
projected field by field as metadata only — id, name, source,
configured/config-only/enabled state with the disabled reason kind
(`policy` / `disabled_list` / `not_in_allowlist`), literal-key
presence, validated key-env names, header count, disabled-model
count, and each provider's models (capped, truncation named) with
context/input/output limits and free/default/small flags — plus the
effective default/small model and their sources, the
disabled/allowlist ids, and counts. Base URLs, literal keys, header
names/values, body fields and merged-warning text are never
selected (a pasted key in the key-env field is dropped, never
echoed; key values are never read, so `has_key_env` never claims a
key is present). The folder comes from the stored session, never
the client: no query parameters (a `?set=`/`?enable=`/`?key=`
selector refuses 400 by name), GET-only with wrong methods 405
(there is no set/enable/disable/key route, because changing
providers stays `boc config` / desktop Settings on the user's own
machine), token required like every `/api/` call, an unknown
session is a 404 rather than an empty list posing as measured, and
a vanished stored folder or unreadable app config refuses 409
rather than listing another folder's set. Listing contacts no
provider, runs no live model discovery and spends nothing. The
panel renders every label as `textContent`, hides on session
switch, refreshes after a turn if left open, names disabled reason
kinds and the default/small models, and has no
set/enable/disable/key control. Asking changes nothing and runs no
turn, so the Experiential Labs guards are untouched (its preset
lists exact: context/input 655360, output 128000, free), settings
name `providers_read_only` in the web surface, and help names the
read-only Providers list. A web terminal (a shell bypasses the
turn permission gate), ACP `systemPrompt` (changing what a turn
obeys), ACP outside `additionalDirectories` (widening what an
editor client can make a turn read), ACP cursor fork points /
audio blocks / client filesystem-terminal capabilities (no
trust-safe shape here), live model discovery over HTTP (contacts
providers; explicit routes stay the picker / `boc models
--catalog`), and ACP `session/delete` (no confirmation field) stay
unimplemented/unadvertised; share links were not expanded.

## Web session worktree list, read-only (round 409, parity rows 38/43)

`GET /api/sessions/{id}/worktrees` (token required) returns the git
worktrees of the repo containing the open session's stored folder —
the diff route's folder rule (stored folder, never client-supplied; a
vanished folder refuses 409 rather than listing another repo) and its
hardened read-only git runner (argv-fixed, no shell, fsmonitor off,
optional locks off so status never writes the index, inherited
`GIT_DIR`/`GIT_WORK_TREE`/`GIT_INDEX_FILE` removed — round 409 also
hardens the diff route that way), parsed by core's porcelain parser,
projected field by field as metadata only — checkout name (basename,
cleaned/capped), branch (cleaned/capped), short HEAD,
main/managed/detached/bare/locked/prunable flags, dirty-file count
(null when not countable, never a posed zero; capped counts say so),
session-folder containment (longest matching checkout prefix), and
bound stored-session count, main checkout first, plus linked/managed/
dirty/locked/prunable counts and the session's own worktree binding.
Full paths, lock-reason text and dirty file names are never selected
(counted only). No query parameters (a `?create=`/`?remove=`/`?prune=`
selector refuses 400 by name), GET-only with wrong methods 405 (there
is no create/remove/prune route, because those mutate checkouts and
branches and stay `boc worktrees` / desktop on the user's own
machine), token required like every `/api/` call, an unknown session
is a 404 rather than an empty list posing as measured, a folder
outside a git repo answers honestly with `is_git_repo: false`, and a
repo git cannot list (or a listing over the byte cap) refuses 409
rather than posing as empty or partial. Like the diff route it does
not consult app config, and the configured `worktree.directory` path
is never selected. Listing creates, removes and prunes nothing. The
panel renders every label as `textContent`, hides on session switch,
refreshes after a turn if left open, names the session's own
checkout, managed/dirty/locked/prunable state and bound sessions, and
has no create/remove/prune control. Asking changes nothing and runs
no turn, so the Experiential Labs guards are untouched, settings name
`worktrees_read_only` in the web surface, and help names the
read-only Worktrees list. A web terminal (a shell bypasses the turn
permission gate), ACP `systemPrompt` (changing what a turn obeys),
ACP outside `additionalDirectories` (widening what an editor client
can make a turn read), ACP cursor fork points / audio blocks / client
filesystem-terminal capabilities (no trust-safe shape here), a session
snapshot/undo list (the snapshot store is per-turn-process, so a
served listing would pose as session state it is not), and ACP
`session/delete` (no confirmation field) stay
unimplemented/unadvertised; share links were not expanded.

## Web session memory list, read-only (round 408, parity rows 38/42)

`GET /api/sessions/{id}/memory` (token required) returns the memory
files a turn in the open session would load into its system prompt,
resolved exactly as the chat bridge resolves them: core `load_memory`
over the session's stored folder plus the config dir (user `MEMORY.md`
and `memory/*.md` topic files first, then project `MEMORY.md` and
`.boc/memory/*.md` topic files, under core's per-file/total/file caps;
the web turn never passes `--no-memory`), projected field by field as
metadata only — file name (basename, cleaned/capped), scope, location
category (user/project root/topic), remember-target flag,
original/loaded chars, loaded lines, truncated flag, in load order —
plus per-scope, remember-target, truncated, total-char and load-error
counts and the core caps. File content, full paths and load-error text
are never selected (counted only — memory is prompt text a listing does
not need). The folder comes from the stored session, never the client:
no query parameters (a `?show=`/`?search=` body selector or a `?add=`
note plant refuses 400 by name), GET-only with wrong methods 405 (there
is no show/search/add/delete route, because reading/searching a body
stays `boc memory show`/`search` on the user's own terminal and adding
a note stays the gated `remember` tool or `boc memory add`, so no note
can be planted over HTTP), token required like every `/api/` call, an
unknown session is a 404 rather than an empty list posing as measured
(an honestly empty catalog answers with its zero counts), a stored
folder that no longer exists refuses 409 rather than listing another
folder's memory, and an unreadable app config refuses 409 rather than
listing memory for a turn that cannot start. Listing reads the same
files a turn would load (symlinks skipped by core, never followed) but
adds nothing to any context, sends nothing and writes nothing. The
panel renders every label as `textContent`, hides on session switch,
refreshes after a turn if left open, names truncated files and
remember targets, and has no show/search/add/delete control. Asking
changes nothing and runs no turn, so the Experiential Labs guards are
untouched, settings name `memory_read_only` in the web surface, and
help names the read-only Memory list. A web terminal (a shell bypasses
the turn permission gate), ACP `systemPrompt` (changing what a turn
obeys), ACP outside `additionalDirectories` (widening what an editor
client can make a turn read), ACP cursor fork points / audio blocks /
client filesystem-terminal capabilities (no trust-safe shape here), a
session snapshot/undo list (the snapshot store is per-turn-process, so
a served listing would pose as session state it is not), and ACP
`session/delete` (no confirmation field) stay
unimplemented/unadvertised; share links were not expanded.

## Web session permission list, read-only (round 407, parity rows 38/12/13)

`GET /api/sessions/{id}/permissions` (token required) returns the
permission rules a turn in the open session would run under, resolved
exactly as the chat bridge resolves them: the persisted gate loaded
from `permissions.json` in the config dir (built-in defaults when no
file exists yet, reported as `file_exists: false` and writing
nothing) layered with the merged config `permission` overlay and
`policies` for the session's stored folder, projected field by field
as metadata only — tool (cleaned/capped), decision, default/custom,
pattern presence and char length, in file order (last match wins) —
plus allow/ask/deny, default/custom and patterned counts, config
layers by source category/tools/rule count/can-loosen, policy layers
by action/effect counts, and merged-warning count. Pattern text,
policy resources, the rules-file path and warning text are never
selected (counted only — a pattern can name a path or command
fragment). The folder comes from the stored session, never the
client: no query parameters (a `?check=` oracle or `?allow=` mutation
selector refuses 400 by name), GET-only with wrong methods 405 (there
is no check/allow/deny/remove/reset route, because changing rules
stays `boc permissions` / desktop Settings on the user's own
machine), token required like every `/api/` call, an unknown session
is a 404 rather than an empty list posing as measured, a stored
folder that no longer exists refuses 409 rather than listing another
folder's layers, and an unreadable app config or rules file refuses
409 rather than a partial set. Per-agent `permission:` overlays and
plan mode apply per turn and are named in the note, never listed as
session state. Listing loads the same files a turn would load but
writes nothing, decides no tool call and runs nothing. The panel
renders every label as `textContent`, hides on session switch,
refreshes after a turn if left open, names patterned rules by length
with text withheld, and has no check/allow/deny/remove/reset
control. Asking changes nothing and runs no turn, so the
Experiential Labs guards are untouched, settings name
`permissions_read_only` in the web surface, and help names the
read-only Permissions list. A web terminal (a shell bypasses the
turn permission gate), ACP `systemPrompt` (changing what a turn
obeys), ACP outside `additionalDirectories` (widening what an editor
client can make a turn read), ACP cursor fork points / audio blocks /
client filesystem-terminal capabilities (no trust-safe shape here),
and ACP `session/delete` (no confirmation field) stay
unimplemented/unadvertised; share links were not expanded.

## Web/attach image attachments (round 414, parity rows 38/31/32/37)

**Image attachments in the web composer and attach clients — pick,
paste, drop or `--image`, through the same core validation and private
staging ACP already used** (rows 38/31/32/37 improve; counts unchanged
**16 present / 28 partial / 0 missing**): the highest-ranked partial is
still serve/web/IDE (row 38), and its composer was text-only — desktop,
`boc chat --image` and ACP image blocks could attach a screenshot, the
served page and `boc attach` could not, so showing the agent a picture
meant leaving the browser/attach session for another surface. So the web
composer gains an Attach button plus paste/drop staging with removable
chips (client caps mirror core: PNG/JPEG/GIF/WebP, 4 per message, 5 MiB
each, 10 MiB total; a refused file names the reason and stages nothing,
chips render as `textContent`, staged images stay staged if the server
refuses the turn and clear once it starts), and `boc attach --image
<path>` (repeatable, also `boc run --attach --image`) reads local files
the user named, sniffing the media type from the bytes and validating
before anything is contacted, so a bad image creates/forks no session;
it needs a prompt on the same command line (stdin turns stay text-only)
and more than 4 refuses by name. Both send `images: [{media_type,
data_base64}]` on the turn body: the server strict-parses it (unknown
fields refuse by name, a junk media type refuses generically un-echoed,
a client file name/path is not a field at all and is never kept, stored
or echoed — staged files get server names `web-image-<n>.<ext>`), core
validates count/size/total, canonical base64 and magic bytes, and the
bytes stage privately (fresh 0700 directory, 0600 files, the round-377
ACP staging shared) for exactly the turn and ride to the chat child as
`--image=<path>`, so configured `attachment.image` limits and storage
are the one-shot CLI's; the staged directory is removed on finish,
cancel and client-gone paths. The 256 KiB body cap rises to 16 MiB (the
ACP line cap) only for an authenticated `POST
/api/sessions/{id}/messages`, decided from the header, so an
unauthenticated or other-route oversized body still refuses 413 before
it is read; text-only turns are byte-identical to before. Settings name
`image_attachments` plus the three caps, help/completions name
`--image`, and row 32's stale note is corrected (desktop and now web
clipboard-image paste exist; OSC52/terminal clipboard and TUI paste
still do not). Candidates weighed and not forced: a web terminal (a
shell bypasses the turn permission gate), ACP `systemPrompt` (changes
what a turn obeys, stays a documented refusal), ACP outside
`additionalDirectories` (would widen what an editor client can make a
turn read), ACP cursor fork points / audio blocks / client
filesystem-terminal capabilities (no trust-safe shape here), arbitrary
stats windows/project slices over HTTP (a client-supplied path/window
selector is exactly the widening the fixed slices avoid), `--file`
upload over attach (arbitrary file upload is a wider surface than
validated image bytes; it still refuses by name pointing at `boc chat
--file`). ACP `session/delete` stays unadvertised (no confirmation
field; every other delete here is confirm-gated). Share links were not
expanded (hosted share still passed on). Still missing on row 38: a web
terminal, a packaged IDE extension, hosted/TLS mode, a built-in browser.
Screenshots `docs/screenshots/serve.png` regenerated (real served page
in the approved near-black design, Attach button visible, assertions
first — a web turn body image and `boc attach --image` both reach the
mock provider as real `image_url` parts, malformed images refuse 400
un-echoed, 401 without token, settings capability/caps, Attach
button/chips in the page; inspected) and `docs/screenshots/help.png`
regenerated for the help lines. Baseline verified first and matched
round 413 exactly (parity 16/28/0 recounted from the table, Cargo 1130 =
1125 unit [242 CLI + 883 core] + 5 E2E, 3 LSP + 1 doc ignored, UI
1848/1848, DEMO check-ui 3574 executed checks, docs site 14 pages clean,
369 screenshots valid and byte-identical mirrored; stale own `boc-*`
/tmp dirs cleared before the DEMO run). Validation: Cargo 1133 (1128
unit [245 CLI + 883 core] + 5 E2E, 3 LSP + 1 doc ignored; 3 new serve
tests; one transient core failure under parallel load in the first full
run, name not captured by the summary grep, then green on two reruns —
no assertion in the new code), UI 1849/1849, DEMO check-ui 3574 executed
checks, clippy/fmt clean, docs site rebuilt (14 pages), 369 screenshots.
Experiential Labs untouched (no provider request reshaped; images ride
the existing `--image` child path and its guards).

## Web session organisation (round 415, parity rows 38/14)

**Session organisation in the web UI — rename, pin and archive
the open session without leaving the browser** (rows 38/14 improve;
counts unchanged **16 present / 28 partial / 0 missing**): the
highest-ranked partial is still serve/web/IDE (row 38), and its
session management stopped at create/fork/delete — desktop and
`boc sessions rename|pin|archive` could organise a session, the
served page could not, so an archived session was a dead end in
the browser (turns refuse it, and unarchiving meant leaving for
the CLI). So `POST /api/sessions/{id}/rename {"title"}`, `/pin
{"pinned": bool}` and `/archive {"archived": bool}` land as core's
own `rename`/`set_pinned`/`set_archived`: the title is trimmed and
validated by core (non-empty, at most 200 characters, no control
characters; a junk title refuses 400 with the value never echoed),
pin and archive are never both set (pinning an archived session
unarchives it, archiving clears any pin and deletes nothing),
and none of the three bumps `updated_at` — organisation is not
activity. Each route takes no query parameters (a `?set=` refuses
400 by name), exactly one strict field (missing/non-boolean refuses
400 un-echoed, unknown fields refuse by name, wrong methods 405,
unknown session 404, no token 401), and a turn running in the
session refuses 409, the fork/delete rule. The response names the
effective verb (`rename`/`pin`/`unpin`/`archive`/`unarchive`)
with the updated session and `deleted: false`; settings name
`session_organize`, help names Rename/Pin/Archive. The page gains
Rename/Pin/Archive buttons beside Fork/New: Rename opens an inline
row prefilled with the current title as an input value (Enter/Save,
Escape/Cancel), Pin/Archive toggle to Unpin/Unarchive following
the stored state the server last returned, the sidebar and search
hits now mark pinned as well as archived sessions, and a running
turn refuses in the page and on the server. The token holder could
already fork and delete the session, so organising it widens nothing
— no new trust, sandbox, network or spend surface. Candidates
weighed and not forced: a web terminal (a shell bypasses the turn
permission gate), ACP `session/delete` (stays unadvertised —
no confirmation field; every other delete here is confirm-gated),
ACP `systemPrompt` (changes what a turn obeys, stays a documented
refusal), ACP outside `additionalDirectories` (would widen what an
editor client can make a turn read), bulk archive/prune over HTTP
(a library-wide destructive sweep stays `boc sessions` with its
dry-run/confirm shape), session export download over HTTP (transcript
exfiltration shape the token does not need; `boc sessions export`
stays the route). Share links were not expanded (hosted share still
passed on). Still missing on row 38: a web terminal, a packaged
IDE extension, hosted/TLS mode, a built-in browser. Screenshots
`docs/screenshots/serve.png` regenerated (real served page in the
approved near-black design, Rename/Pin/Archive buttons visible,
assertions first — rename trims, pin/archive invariants hold,
junk title refuses 400 un-echoed, query selector 400, wrong method
405, 401 without token, settings capability, buttons in the page;
inspected) and `docs/screenshots/help.png` regenerated for the help
lines. Baseline verified first and matched round 414 exactly (parity
16/28/0 recounted from the table, Cargo 1133 = 1128 unit [245 CLI +
883 core] + 5 E2E, 3 LSP + 1 doc ignored, UI 1849/1849, DEMO check-ui
3574 executed checks, docs site 14 pages clean, 369 screenshots valid
and byte-identical mirrored). Validation: Cargo 1135 (1130 unit [247
CLI + 883 core] + 5 E2E, 3 LSP + 1 doc ignored; 2 new serve tests),
UI 1849/1849, DEMO check-ui 3574 executed checks, clippy/fmt clean,
docs site rebuilt (14 pages), 369 screenshots. Experiential Labs
untouched (no turn runs, no provider request reshaped).

## Web manual compaction (round 416, parity rows 38/25)

**Manual compaction in the web UI — preview the shrink, then confirm
it, without leaving the browser** (rows 38/25 improve; counts
unchanged **16 present / 28 partial / 0 missing**): the highest-
ranked partial is still serve/web/IDE (row 38), and a long session
open in the browser could not be compacted there — desktop
`/compact` and `boc sessions compact-history` could shrink its
history, the served page could not, so context management meant
leaving for another surface. So `POST /api/sessions/{id}/compact-
history {"keep_recent"?, "confirm"?}` lands as core's own
`compact_messages_manual`: the deterministic offline extractive
summary (no model contacted, nothing billed), system messages and
the recent tail (default 6, `keep_recent` 0–10000, the CLI `--keep`
bound) kept verbatim, and a summary that would not shrink the
estimated context replaces nothing (`skip_reason`
`nothing_to_summarize`/`would_not_shrink`). The default is a preview
— `dry_run: true`, nothing changed, exact message/token counts — and
only `{"confirm": true}` applies, the CLI's dry-run/`--yes` shape,
recomputed from the stored transcript at apply time so preview and
apply cannot drift in method (if the history changed since the
preview, the apply response reports what actually happened,
including a skip). The response carries counts only: the summary
text and message bodies, which hold excerpts, are never returned on
this route — the compacted transcript reads back through the normal
session route. No query parameters (a `?keep=` refuses 400 by name),
strict fields (unknown refuse by name, junk `keep_recent`/`confirm`
refuse 400 un-echoed, wrong methods 405, unknown session 404, no
token 401), and a turn running in the session refuses preview and
apply with 409, the fork/delete rule. Settings name
`session_compact_history` + `compact_keep_recent_default`, help
names Compact preview/confirm. The page gains a Compact button
beside Rename/Pin/Archive: it previews first, shows the exact counts
and the fork-first warning in an inline row (textContent only), and
only the explicit Compact history button applies; a skip is
explained, not confirmed, and after applying the transcript reloads.
The token holder could already delete the session outright, so
confirm-gated compaction widens nothing — no new trust, sandbox,
network or spend surface; task list and recorded usage stay, forks
and backups are untouched, and the replaced messages are gone from
this session only. Candidates weighed and not forced: a web terminal
(a shell bypasses the turn permission gate), ACP `session/delete`
(stays unadvertised — no confirmation field; every other delete here
is confirm-gated), ACP `systemPrompt` (stays a documented refusal),
ACP outside `additionalDirectories` (would widen what an editor
client can make a turn read), model-generated summary over HTTP (a
billed provider call stays the explicit desktop/CLI summarize job;
this route is offline-only by construction), session export download
over HTTP (transcript exfiltration shape; `boc sessions export`
stays the route), edit/regenerate over HTTP (transcript truncation
plus a billed re-run is a bigger shape than this round). Share links
were not expanded (hosted share still passed on). Still missing on
row 38: a web terminal, a packaged IDE extension, hosted/TLS mode, a
built-in browser. Screenshots `docs/screenshots/serve.png`
regenerated (real served page in the approved near-black design,
Compact button visible, assertions first — dry-run preview honest
skip, confirm-on-skip replaces nothing, junk keep refuses 400 un-
echoed, query selector 400, wrong method 405, 401 without token,
settings capability, button/confirm row in the page; the populated
apply shape is Rust-tested; inspected) and
`docs/screenshots/help.png` regenerated for the help lines. Baseline
verified first and matched round 415 exactly (parity 16/28/0
recounted from the table, Cargo 1135 = 1130 unit [247 CLI + 883
core] + 5 E2E, 3 LSP + 1 doc ignored, UI 1849/1849, DEMO check-ui
3574 executed checks, docs site 14 pages clean, 369 screenshots
valid and byte-identical mirrored). Validation: Cargo 1137 (1132
unit [249 CLI + 883 core] + 5 E2E, 3 LSP + 1 doc ignored; 2 new
serve tests), UI 1849/1849, DEMO check-ui 3574 executed checks,
clippy/fmt clean, docs site rebuilt (14 pages), 369 screenshots.
Experiential Labs untouched (no turn runs, no provider request
reshaped).

## Web library maintenance (round 417, parity rows 38/14)

**Library maintenance in the web UI — dedupe, archive-stale, prune
and database compact, preview then confirm** (rows 38/14 improve;
counts unchanged **16 present / 28 partial / 0 missing**): the
highest-ranked partial is still serve/web/IDE (row 38), and the
bulk library operations were CLI-only — `boc sessions dedupe`,
`archive-stale`, `prune` and `compact` could clean the library,
the served page could only organise and compact one session at a
time, so housekeeping meant leaving for a terminal. So
`POST /api/sessions/maintenance {"action", "days"?,
"include_worktrees"?, "confirm"?}` lands as core's own plan/apply
pairs for all five actions (`dedupe-archive`,
`dedupe-delete-archived`, `archive-stale`, `prune`,
`compact-db`), so the safety shape is exactly the CLI's: dedupe
deletion stays the second step (only already-archived copies
carrying nothing the keeper does not duplicate; keepers
untouched), stale/prune skip worktree-bound sessions unless
`include_worktrees` is explicitly set (and even then only the
session row goes, never a checkout), pinned sessions are never
candidates, and compact-db rebuilds the file from live data and
deletes no session. The default is a preview — `dry_run: true`,
nothing changed, exact affected/skipped counts — and only
`{"confirm": true}` applies, recomputed from the stored library
at apply time so preview and apply cannot drift in method.
`days` is required for archive-stale/prune (0–36500, the CLI
bound) and refused by name where it does not apply, as is
`include_worktrees`; responses carry counts and capped
candidate ids/message counts only — titles, project paths and
transcript text are never selected. No query parameters (a
`?action=` refuses 400 by name), strict fields (unknown refuse
by name, junk action/days/flags refuse 400 un-echoed, wrong
methods 405, no token 401), and any running turn refuses
preview and apply with 409 (bulk archiving/deleting/rebuilding
under a turn writing its session would race it). Settings name
`library_maintenance` + the action list, help names Maintenance
preview/confirm. The page gains a Maintenance button and panel:
pick an action (days/worktree fields appear only where they
apply), Preview shows the exact counts and candidate ids
(textContent only), a zero-affected preview offers no Apply,
and only the explicit Apply button confirms. The token holder
could already delete any session outright, so confirm-gated
maintenance widens nothing — no new trust, sandbox, network or
spend surface. Candidates weighed and not forced: backup/
export/import over HTTP (file-writing and transcript hand-out
stay CLI/desktop), a web terminal (a shell bypasses the turn
permission gate), ACP `session/delete` (stays unadvertised — no
confirmation field), ACP `systemPrompt` (stays a documented
refusal), ACP outside `additionalDirectories` (would widen what
an editor client can make a turn read), session export download
over HTTP (transcript exfiltration shape). Share links were not
expanded (hosted share still passed on). Still missing on row
38: a web terminal, a packaged IDE extension, hosted/TLS mode,
a built-in browser. Screenshots `docs/screenshots/serve.png`
regenerated (real served page in the approved near-black
design, Maintenance button visible, assertions first —
compact-db/dedupe dry-run previews, junk/inapplicable/query
refusals un-echoed, wrong method 405, 401 without token,
settings capability, button/panel in the page; the apply shapes
are Rust-tested; inspected) and `docs/screenshots/help.png`
regenerated for the help lines. Baseline verified first and
matched round 416 exactly (parity 16/28/0 recounted from the
table, Cargo 1137 = 1132 unit [249 CLI + 883 core] + 5 E2E, 3
LSP + 1 doc ignored, UI 1849/1849, DEMO check-ui 3574 executed
checks, docs site 14 pages clean, 369 screenshots valid and
byte-identical mirrored; /tmp had filled with stale own boc-*
Chrome profiles, cleared only those, zero assertion failures).
Validation: Cargo 1139 (1134 unit [251 CLI + 883 core] + 5 E2E,
3 LSP + 1 doc ignored; 2 new serve tests), UI 1849/1849, DEMO
check-ui 3574 executed checks, clippy/fmt clean, docs site
rebuilt (14 pages), 369 screenshots. Experiential Labs
untouched (no turn runs, no provider request reshaped).

## Web/attach text-file attachments (round 418, parity rows 38/37/27)

**Text-file attachments in the web UI and attach clients —
`--file` over attach, pick/drop in the page** (rows 38/37/27
improve; counts unchanged **16 present / 28 partial / 0
missing**): the highest-ranked partial is still serve/web/IDE
(row 38), and text files were the composer capability
`boc chat --file` already had that the served page and attach
clients lacked — only `--image` uploaded, and
`boc run --attach --file` refused by name. So the turn body
gains `files: [{name, content}]`: the page's Attach button,
paste and drop stage text files beside images (chips with
remove, duplicate/binary/oversized refuse in the page by
name, staged files stay staged on a server refusal and clear
once the turn starts), and `boc attach --file <path>` / `-f`
(also `boc run --attach --file`, repeatable up to 16) reads
local regular files the user named and validates them before
anything is contacted, so a bad file creates/forks no
session; only the bare file name and its text leave the
client machine, never the local path. The name is a bare
display label only (non-empty, at most 200 characters, no
path separators or control characters, never `.`/`..`,
unique within the turn — core `attach_text_contents`, the
uploaded twin of `--file`'s loader sharing its section
builder), content must be text (no NUL; an image-content
file over attach refuses by name pointing at `--image`),
wire caps are 256k characters each / 1M total, and what
joins the model-facing prompt is capped exactly like
`--file` (32k characters each, 128k total, truncation named
in the section and in the session line's `files` outcomes —
label/kind/status/sizes only) under an attached-context
header labelling the contents data, not instructions; the
stored prompt stays as typed. Unknown fields refuse by
name, junk names/content refuse by file position only
un-echoed, no server-side path is ever read for a client and
nothing is written into the project: the server stages the
validated files as a private manifest (fresh 0700
`boc-web-files-*` directory, 0600 `manifest.json`) for
exactly the turn, names it to the chat child by bridge env
(`BOC_SERVE_ATTACHED_FILES`, set only for that child,
removed for every other including ACP, never in argv), and
the child honours only that staged-manifest shape under the
serve bridge and re-validates through core before storage
or contact; the directory is removed on finish, cancel and
client-gone paths. Settings name `text_file_attachments` +
the caps, help names text-file attachments and attach
`--file`, completions carry `--file`/`-f` on both attach
spellings. The token holder could already paste the same
text into the prompt, so this widens no trust, sandbox,
network or spend surface. Candidates weighed and not
forced: backup/export/import over HTTP (file-writing and
transcript hand-out stay CLI/desktop), a web terminal (a
shell bypasses the turn permission gate), ACP
`session/delete` (stays unadvertised — no confirmation
field), ACP `systemPrompt` (stays a documented refusal),
ACP outside `additionalDirectories` (would widen what an
editor client can make a turn read). Share links were not
expanded (hosted share still passed on). Still missing on
row 38: a web terminal, a packaged IDE extension,
hosted/TLS mode, a built-in browser. Screenshots
`docs/screenshots/serve.png` regenerated (real served page
in the approved near-black design, composer placeholder
naming text files, assertions first — web file turn and
attach `--file` reach the mock under the attached-context
header, stored prompt clean, path-shaped/binary refusals
un-echoed, 401 without token, settings capability, staging
in the page; inspected) and `docs/screenshots/help.png`
regenerated for the help lines. Baseline verified first and
matched round 417 exactly (parity 16/28/0 recounted from the
table, Cargo 1139 = 1134 unit [251 CLI + 883 core] + 5 E2E,
3 LSP + 1 doc ignored, UI 1849/1849, DEMO check-ui 3574
executed checks, docs site 14 pages clean, 369 screenshots
valid and byte-identical mirrored; zero assertion
failures). Validation: Cargo 1142 (1137 unit [253 CLI + 884
core] + 5 E2E, 3 LSP + 1 doc ignored; 1 new core + 2 new
serve tests), UI 1850/1850, DEMO check-ui 3574 executed
checks, clippy/fmt clean, docs site rebuilt (14 pages), 369
screenshots. Experiential Labs untouched (no turn runs, no
provider request reshaped).
