/* Round 28 pin/archive sessions: sidebar buttons + archived
 * toggle, shell commands, CLI verbs, DEMO simulation honesty.
 * Static checks in the style of permissions.test.mjs — the Tauri
 * shell cannot compile on the dev VM (no webkit2gtk/gtk dev
 * libraries), so these pin the contract between ui/, src-tauri/,
 * core and the CLI. Core behaviour itself is unit-tested in
 * crates/core/src/sessions.rs.
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const app = read("ui/app.js");
const shell = read("src-tauri/src/main.rs");
const core = read("crates/core/src/sessions.rs");
const exportCore = read("crates/core/src/export.rs");
const cli = read("crates/cli/src/main.rs");

test("ui wiring: invoke names match shell commands, older shell disables", () => {
  for (const cmd of ["set_session_pinned", "set_session_archived"]) {
    assert.ok(app.includes(`invoke("${cmd}"`), `app.js must call ${cmd}`);
    assert.ok(app.includes(`case "${cmd}":`), `DEMO must simulate ${cmd}`);
    assert.ok(shell.includes(`fn ${cmd}(`), `shell must define ${cmd}`);
    assert.ok(shell.includes(`${cmd},`), `shell must register ${cmd}`);
    assert.ok(app.includes(`isUnknownCommand(err, "${cmd}")`),
      `older shell without ${cmd} must disable honestly`);
  }
  assert.match(app, /caps\.pinSession = false/);
  assert.match(app, /caps\.archiveSession = false/);
  /* DTO carries the flags the sidebar renders. */
  assert.match(shell, /pinned: session\.is_pinned\(\)/);
  assert.match(shell, /archived: session\.is_archived\(\)/);
});

test("sidebar: pinned first, archived behind a labelled toggle", () => {
  assert.match(app, /function sortSessions\(\)/);
  assert.match(app, /Archived \(" \+ archivedCount \+ "\)/);
  assert.match(app, /aria-expanded/);
  assert.match(app, /aria-pressed/);
  assert.match(app, /Pin session /);
  assert.match(app, /Archive session /);
  /* Archiving the open session moves to the next active one. */
  assert.match(app, /state\.sessions\.find\(\(x\) => !x\.archived\)/);
  /* Search hits flag archived sessions instead of hiding them. */
  assert.match(app, /hit\.archived \? " · archived"/);
});

test("demo simulates and labels itself, persists nothing", () => {
  assert.match(app, /scene === "pin-archive"/);
  assert.match(app, /DEMO: " \+ \(pinned \? "pinned" : "unpinned"\)/);
  assert.match(app, /nothing was deleted; find it under Archived/);
  /* A DEMO fork inherits neither pin nor archive, like core. */
  assert.match(app, /pinned: false, archived: false/);
});

test("core + cli contract: invariant, ordering, verbs, filters", () => {
  assert.match(core, /pub fn set_pinned/);
  assert.match(core, /pub fn set_archived/);
  assert.match(core, /archived_at IS NOT NULL.*pinned_at IS NULL/s);
  assert.match(cli, /"pin" \| "unpin" \| "archive" \| "unarchive"/);
  assert.match(cli, /--pinned\|--archived/);
  assert.match(cli, /nothing was deleted — search and backups still/);
});

/* Round 29 prune: CLI-only for now (no desktop-UI button yet,
 * honestly). These pin the safety contract: dry run by default,
 * explicit age, worktree-bound skipped unless included. */
test("prune contract: dry-run default, explicit age, worktree skip", () => {
  assert.match(core, /pub fn prune_candidates/);
  assert.match(core, /pub fn prune_archived_before/);
  /* Age is archived_at, and pinned/active are never candidates. */
  assert.match(core, /s\.archived_at <= \?1/);
  assert.match(core, /s\.pinned_at IS NULL/);
  assert.match(cli, /sessions prune --older-than <days>/);
  assert.match(cli, /dry run: nothing was deleted/);
  assert.match(cli, /the age is explicit on purpose/);
  assert.match(cli, /--include-worktrees deletes the session only/);
  /* No UI surface claims prune exists in the desktop app yet. */
  assert.ok(!app.includes("sessions prune"),
    "prune is CLI-only until a UI button is actually wired");
});

/* Round 30 archive-stale: CLI-only for now (no desktop-UI button
 * yet, honestly). These pin the safety contract: dry run by
 * default, explicit inactivity age, pinned/archived never
 * candidates, worktree-bound skipped unless included, and the
 * prune clock starting at archiving — not at last activity. */
test("archive-stale contract: dry-run default, explicit age, prune clock", () => {
  assert.match(core, /pub fn stale_candidates/);
  assert.match(core, /pub fn archive_stale_before/);
  /* Inactivity is updated_at; pinned and archived are excluded. */
  assert.match(core, /s\.archived_at IS NULL AND s\.pinned_at IS NULL/);
  assert.match(core, /s\.updated_at <= \?1/);
  /* The archive stamp may not predate the cutoff. */
  assert.match(core, /archived_at_ms < cutoff_ms/);
  assert.match(cli, /sessions archive-stale --inactive-days <days>/);
  assert.match(cli, /dry run: nothing was archived/);
  assert.match(cli, /the inactivity age is explicit on/);
  assert.match(cli, /--include-worktrees archives the session only/);
  assert.match(cli, /prune clock starts now, at archiving/);
  /* No UI surface claims archive-stale exists in the desktop app yet. */
  assert.ok(!app.includes("archive-stale"),
    "archive-stale is CLI-only until a UI button is actually wired");
});

/* Round 31 stats: CLI-only read-only overview. Buckets must stay
 * the exact archive-stale/prune candidate shapes so the numbers
 * match the dry runs, and no UI surface may claim it exists in
 * the desktop app yet. */
test("stats contract: read-only, candidate-shape buckets, CLI-only", () => {
  assert.match(core, /pub fn library_stats/);
  assert.match(core, /STATS_AGE_DAYS: \[i64; 3\] = \[30, 90, 180\]/);
  /* Stale = active + inactive; archived age = archived_at clock;
   * both exclude pinned, like the bulk previews. */
  assert.match(core, /s\.archived_at IS NULL AND s\.updated_at <= \?1/);
  assert.match(core, /s\.archived_at IS NOT NULL AND s\.archived_at <= \?1/);
  assert.match(cli, /sessions stats \[--json\]/);
  assert.match(cli, /read-only — nothing was changed/);
  assert.match(cli, /not the database file size/);
  assert.match(cli, /skipped by default/);
  assert.ok(!app.includes("sessions stats"),
    "stats is CLI-only until a UI surface is actually wired");
});

/* Round 32 compact (database disk): CLI-only for now (no
 * desktop-UI button yet, honestly; round 92's /compact is the
 * different history compaction). These pin the safety contract:
 * dry run by default, integrity checked, no session deleted,
 * backups untouched. */
test("compact contract: dry-run default, integrity, CLI-only", () => {
  assert.match(core, /pub fn database_size/);
  assert.match(core, /pub fn compact/);
  assert.match(core, /freelist_count/);
  assert.match(core, /PRAGMA quick_check/);
  assert.match(core, /wal_checkpoint\(TRUNCATE\)/);
  assert.match(core, /VACUUM/);
  assert.match(cli, /sessions compact \[--yes\] \[--json\]/);
  assert.match(cli, /dry run: nothing was compacted/);
  assert.match(cli, /no session was deleted/);
  assert.match(cli, /backups and/);
  assert.ok(!app.includes("sessions compact --"),
    "disk compact is CLI-only until a UI button is actually wired");
});

/* Round 34 dedupe finder + round 35 archive-copies + round 36
 * delete-archived-copies: CLI-only (no desktop-UI surface yet,
 * honestly). These pin the safety contract: exact match only
 * (the round-33 rule), blanks never group, a suggested keeper
 * with warnings, plain dedupe read-only, --archive-copies
 * dry-run-first and reversible (pinned/worktree/already-
 * archived/archived-keeper copies skipped), and deletion only
 * as the second step for already-archived copies carrying
 * nothing the keeper does not duplicate (--yes alone refused,
 * the two steps cannot combine). */
test("dedupe contract: finder + archive + delete-archived, CLI-only", () => {
  assert.match(exportCore, /pub fn find_duplicate_groups/);
  assert.match(exportCore, /pub fn plan_duplicate_archive/);
  assert.match(exportCore, /pub fn archive_duplicate_copies/);
  assert.match(exportCore, /pub fn plan_duplicate_delete/);
  assert.match(exportCore, /pub fn delete_archived_duplicate_copies/);
  assert.match(exportCore, /not archived — deletion is the second step/);
  assert.match(core, /pub fn delete_archived_sessions/);
  assert.match(exportCore, /blank_sessions/);
  assert.match(exportCore, /suggested_keeper/);
  assert.match(exportCore, /keeper_rank/);
  assert.match(exportCore, /already archived/);
  assert.match(exportCore, /worktree-bound — skipped/);
  assert.match(core, /pub fn message_payload_bytes/);
  assert.match(core, /pub fn archive_sessions/);
  assert.match(cli, /sessions dedupe \[--archive-copies\|--delete-archived-copies\] \[--yes\] \[--json\]/);
  assert.match(cli, /dry run only: nothing was deleted/);
  assert.match(cli, /--yes alone deletes nothing and is refused/);
  assert.match(cli, /cannot combine/);
  assert.match(cli, /deleted permanently/);
  assert.match(cli, /nothing was deleted — archived/);
  assert.match(cli, /near-duplicates\/forks/);
  /* No UI surface claims dedupe exists in the desktop app yet. */
  assert.ok(!app.includes("sessions dedupe"),
    "dedupe is CLI-only until a UI surface is actually wired");
});

/* Round 38 single-session delete: the sidebar delete already
 * existed behind a confirm dialog; the CLI had no equivalent
 * (dedupe's manual route pointed at the app). These pin the
 * safety contract: dry run by default previewing what
 * cascades, --yes deletes via core delete_returning_detail
 * (report captured in the delete transaction), pinned and
 * worktree-bound sessions warned about by name, archiving
 * offered as the reversible option. */
test("delete contract: dry-run default, cascade preview, warnings", () => {
  assert.match(core, /pub fn delete_returning_detail/);
  assert.match(core, /captured in the same transaction/);
  assert.match(cli, /sessions delete <id> \[--yes\] \[--json\]/);
  assert.match(cli, /would delete:/);
  assert.match(cli, /dry run — nothing was deleted/);
  assert.match(cli, /this session is pinned/);
  assert.match(cli, /checkout and branch stay on disk/);
  assert.match(cli, /archive instead \(reversible\)/);
  assert.match(cli, /permanent for this session/);
  /* The sidebar delete keeps its confirm dialog + shell path. */
  assert.match(app, /invoke\("delete_session"/);
  assert.match(app, /Delete session\?/);
});

/* Round 39 list/search JSON: list and search were the last
 * text-only session surfaces, so scripts scraped the human
 * list. These pin the contract: both speak --json (empty is
 * count 0, not an error), search --limit is 1-1000 with the
 * old fixed 50 as default, --pinned/--archived cannot
 * combine, `--` makes a --json query literal, and the list
 * counts messages in one core query (no per-session COUNT). */
test("list/search JSON contract: --json, --limit, literal --", () => {
  assert.match(core, /pub fn list_with_message_counts/);
  assert.match(core, /LEFT JOIN messages/);
  assert.match(cli, /sessions \[list\] \[--pinned\|--archived\] \[--max-count <n>\|-n <n>\]/); // round 364
  assert.match(cli, /sessions search <query\.\.\.> \[--json\] \[--limit <n>\]/);
  assert.match(cli, /--pinned and --archived cannot combine/);
  assert.match(cli, /--limit \{n\} is out of range — use 1 to 1000 hits/);
  assert.match(cli, /"filter": filter/);
  assert.match(cli, /"hits": hits\.iter\(\)\.map\(session_search_hit_json\)/);
  assert.ok(!cli.includes("store.message_count(&s.id)"),
    "list must not go back to one COUNT per session");
});

/* Round 40 usage JSON: `boc usage --json` used to take --json
 * as the session id and silently report zeroes, a typo'd id
 * did the same, and the recent-calls list core computes was
 * never shown. These pin the contract: --json/--recent parse
 * as flags anywhere, unknown flags/duplicates refuse by name,
 * the session id resolves by unique prefix with unknown ids
 * refused, unknowns stay null in JSON, and text only grows
 * the recent list when --recent is given. */
test("usage JSON contract: flags not ids, prefix, recent", () => {
  assert.match(cli, /usage \[session-id\] \[--json\] \[--recent <n>\]/);
  assert.match(cli, /fn parse_usage_args/);
  assert.match(cli, /unknown flag \{other:\?\}/);
  assert.match(cli, /--recent \{n\} is out of range — use 0 to 1000 calls/);
  assert.match(cli, /store\.resolve_id\(id_or_prefix\)/);
  assert.match(cli, /no session matching \{id_or_prefix:\?\}/);
  assert.match(cli, /"unknown_cost_calls": t\.unknown_cost_calls/);
  assert.match(cli, /"recent": summary\.recent\.iter\(\)\.map\(usage_record_json\)/);
  assert.match(cli, /if parsed\.recent_given/);
  assert.ok(!cli.includes("let session_id = args.get(1)"),
    "usage must not take its first argument as the session id verbatim");
});

/* Round 41 models/MCP JSON: `boc models --json` and
 * `boc mcp --json` used to ignore every argument and print the
 * human list (a typo'd provider/subcommand did too, and extra
 * connect arguments were ignored while installing). These pin
 * the contract: flags parse anywhere, unknown
 * provider/subcommand/flag refuse by name before any install,
 * --free filters to known-free models, empty static lists are
 * labelled live-discovery (not "no models"), and catalog JSON
 * uses kebab-case transport/auth with null url/command. */
test("models/MCP JSON contract: flags not ignored, refusals first", () => {
  assert.match(cli, /models \[provider-id\] \[--json\] \[--free\]/);
  assert.match(cli, /fn parse_models_args/);
  assert.match(cli, /unknown provider \{id:\?\}/);
  assert.match(cli, /no endpoint was contacted/);
  assert.match(cli, /"free_only": parsed\.free_only/);
  assert.match(cli, /mcp \[list\] \[--json\] \| boc mcp connect <id> \[--json\]/);
  assert.match(cli, /fn parse_mcp_args/);
  assert.match(cli, /unknown mcp subcommand \{other:\?\}/);
  assert.match(cli, /more than one catalog id given/);
  assert.match(cli, /"streamable-http"/);
  assert.match(cli, /"entry_id": result\.entry_id/);
  assert.ok(!cli.includes('Some("mcp") if args.get(1)'),
    "mcp must parse arguments, not ignore everything after connect <id>");
});

/* Round 43 utility JSON: doctor/worktrees/diff/web/lsp/update/
 * import were the last CLI surfaces ignoring unrecognised
 * arguments (a typo'd worktrees subcommand listed, a web search
 * token vanished from the query, lsp took --json as a path, an
 * extra import argument imported anyway). These pin the
 * contract: strict parsers refuse by name before anything runs
 * or is written, each command speaks --json, web content is
 * marked untrusted, LSP diagnostics come from the structured
 * core report, and an imported API key is presence-only. */
test("utility JSON contract: strict args, JSON, no secret echo", () => {
  const lspCore = read("crates/core/src/lsp.rs");
  for (const fn of ["parse_doctor_args", "parse_worktrees_args",
                    "parse_diff_args", "parse_web_args", "parse_lsp_args",
                    "parse_update_args", "parse_import_args"]) {
    assert.match(cli, new RegExp(`fn ${fn}`), `${fn} must exist`);
  }
  assert.match(cli, /unknown worktrees subcommand \{other:\?\}/);
  assert.match(cli, /unknown web subcommand \{other:\?\}/);
  assert.match(cli, /unknown update subcommand \{other:\?\}/);
  assert.match(cli, /--limit \{n\} is out of range — use 1 to 10 results/);
  assert.match(cli, /"untrusted": true/);
  assert.match(cli, /"has_api_key":/);
  assert.ok(!cli.includes('"api_key": p.api_key'),
    "import JSON must never echo the key value");
  assert.match(lspCore, /pub struct LspReport/);
  assert.match(lspCore, /pub async fn diagnose\(/);
  assert.match(cli, /"complete": r\.complete/);
  assert.ok(!cli.includes('let allow_private = args.iter().any(|a| a == "--allow-private")'),
    "web must parse arguments, not scan for flags and drop the rest");
  assert.ok(!cli.includes('args.get(1).map(|s| s.as_str()) == Some("apply")\n            let positional'),
    "diff must parse arguments, not take leading positionals and ignore flags");
});

/* Round 46 session-verb JSON: pin/unpin/archive/unarchive,
 * rename, fork, export, import, backup and restore were the
 * last CLI surfaces with no --json report, and repeats
 * silently won (a second --format/--out/--upto overwrote the
 * first; `export --out --force` took the flag as a path).
 * These pin the contract: strict parsers refuse by name
 * before anything is written, each verb speaks --json,
 * --json inside a title stays title text, and export --json
 * needs --out because stdout is the export itself. */
test("session verbs JSON contract: strict args, JSON reports", () => {
  for (const fn of ["parse_organize_args", "parse_rename_args",
                    "parse_fork_args", "parse_export_args",
                    "parse_session_import_args", "parse_backup_args",
                    "parse_restore_args", "session_summary_json"]) {
    assert.match(cli, new RegExp(`fn ${fn}`), `${fn} must exist`);
  }
  assert.match(cli, /sessions pin\|unpin\|archive\|unarchive <id> \[--json\]/);
  assert.match(cli, /sessions rename \[--json\] <id>/);
  assert.match(cli, /stdout is the export itself/);
  assert.match(cli, /"skipped_duplicate": true/);
  assert.match(cli, /"usage_copied": false/);
  assert.match(cli, /"usage_fabricated": false/);
  assert.ok(!cli.includes('format_arg = Some(rest.next()'),
    "export must parse strictly, not let a second --format win");
  assert.ok(!cli.includes('"--keep-project" => keep_project = true'),
    "import/restore must refuse repeated flags, not accept them");
});

/* Round 47 shell completions: 19 commands with subcommands and
 * strict flags, but no completion for any shell. One spec in
 * core generates static bash/zsh/fish/PowerShell scripts
 * (names only — dynamic_values: false, no session ids looked
 * up), pinned to the CLI dispatch table by a Rust unit test so
 * a new command cannot silently miss completion. */
test("completions contract: one spec, four shells, static only", () => {
  const completionsCore = read("crates/core/src/completions.rs");
  assert.match(cli, /fn parse_completions_args/);
  assert.match(cli, /completions <bash\|zsh\|fish\|powershell> \[--json\]/);
  assert.match(cli, /"dynamic_values": false/);
  assert.match(cli, /completion_spec_matches_dispatch_and_json_shape/);
  assert.match(completionsCore, /pub const COMMANDS/);
  for (const gen of ["bash_script", "zsh_script", "fish_script",
                     "powershell_script"]) {
    assert.match(completionsCore, new RegExp(`fn ${gen}`), `${gen} must exist`);
  }
  assert.match(completionsCore, /complete -F _boc boc/);
  assert.match(completionsCore, /#compdef boc/);
  assert.match(completionsCore, /Register-ArgumentCompleter -CommandName boc/);
  assert.match(completionsCore, /Static: command\/subcommand\/flag names only/);
});

/* Round 48 per-command help: the full usage text passed 400
 * lines and `boc sessions --help` was an error. Now
 * `boc help <command> [<subcommand>]` and exact-position
 * `--help`/`-h`/`help` after a command/subcommand render an
 * excerpt of that same usage text (one source, pinned by a
 * Rust test over every spec topic); a help word inside a
 * prompt/title/query stays literal, unknown topics refuse by
 * name, and completions offer the help words + topics. */
test("help contract: per-command topics, exact position only", () => {
  const completionsCore = read("crates/core/src/completions.rs");
  assert.match(cli, /fn help_topic/);
  assert.match(cli, /fn render_help/);
  assert.match(cli, /const USAGE_TEXT/);
  assert.match(cli, /help \[<command> \[<subcommand>\]\]/);
  assert.match(cli, /every_topic_renders_from_the_usage_text/);
  assert.match(cli, /unknown help topic/);
  assert.match(completionsCore, /HELP_WORDS/);
  assert.match(completionsCore, /help topic/);
});

/* Round 49 config inspection: serde ignores unknown fields, so
 * a typo'd config key (`defualt_model`, `baseUrl`) silently did
 * nothing. `boc config [show|validate|path] [--json]` names
 * unknown keys with a did-you-mean and shows the effective
 * config redacted (literal keys by presence only, MCP args
 * counted, URL credentials/query stripped); validate exits 1
 * on unknown keys/errors, show only on an unparseable file,
 * and nothing is ever created or written. CLI-only. */
test("config contract: unknown keys named, secrets redacted, read-only", () => {
  const configCore = read("crates/core/src/config.rs");
  assert.match(cli, /fn parse_config_args/);
  assert.match(cli, /config \[show\|validate\|path\] \[--json\]/);
  assert.match(cli, /inspect_config/);
  assert.match(configCore, /pub fn inspect_config/);
  assert.match(configCore, /pub fn unknown_config_keys/);
  assert.match(configCore, /has_literal_api_key/);
  assert.match(configCore, /args_count/);
  assert.match(configCore, /fn redact_url/);
  assert.match(configCore, /unknown_keys_named_with_suggestions_at_every_level/);
  assert.match(configCore, /inspect_redacts_secrets_and_reports_env_overrides/);
  assert.match(configCore, /inspect_missing_empty_and_broken_files_create_nothing/);
  /* The known-key lists must cover every field AppConfig reads,
   * or a real setting would be flagged as a typo. */
  for (const key of ["providers", "default_model", "mcp", "update_url",
                     "enable_project_hooks", "close_to_tray", "model_pricing"]) {
    assert.match(configCore, new RegExp(`"${key}"`), `${key} must be known`);
  }
});

/* Round 51 provider resolution: configured providers were
 * invisible to the CLI (models listed only built-in presets,
 * chat accepted only built-in ids, Settings/keyring and literal
 * keys were ignored, default_model was read by nothing that
 * chats). One core rule now serves shell, models and chat;
 * `boc chat --default` uses default_model; key source printed,
 * value never; missing/unsafe endpoints refused first. */
test("provider contract: one resolution rule, default chat, key sources", () => {
  const providerCore = read("crates/core/src/provider.rs");
  assert.match(providerCore, /pub fn resolve_provider/);
  assert.match(providerCore, /pub fn resolved_providers/);
  assert.match(providerCore, /pub fn endpoint_problem/);
  assert.match(providerCore, /\[redacted\]/);
  assert.match(shell, /resolve_provider\(&merged\.config, preset_id\)/); // round 226 merged
  assert.match(cli, /fn resolve_chat_provider/);
  assert.match(cli, /fn select_chat_key/);
  assert.match(cli, /chat \[flags\] \(<preset> <model> \| --default\) \[<prompt\.\.\.>\]/);
  assert.match(cli, /--default must come before the prompt/);
  assert.match(cli, /"config_only": r\.config_only/);
  assert.match(cli, /"has_literal_api_key": r\.literal_api_key\.is_some\(\)/);
  assert.ok(!cli.includes("preset_by_id(&chat.preset)"),
    "chat must resolve configured providers, not only built-in presets");
});

/* Round 52 session continue: every headless turn created a new
 * session, so an app/CLI conversation could not be continued
 * from the terminal. `boc chat --session <id-or-prefix>` /
 * `--continue` carry history + task list over, root tools at
 * the session's binding, store the typed prompt before the run,
 * and refuse archived/unknown/missing-folder sessions first. */
test("chat contract: --session/--continue continue, never duplicate", () => {
  assert.match(cli, /fn resolve_prior_session/);
  assert.match(cli, /fn persist_chat_turn/);
  assert.match(cli, /\[--session <id-or-prefix> \| --continue \| --fork <id-or-prefix> \[--upto <n>\]\]/);
  assert.match(cli, /--session and --continue contradict each other/);
  assert.match(cli, /cannot combine with --session\/--continue/);
  assert.match(cli, /is archived — unarchive it first/);
  assert.match(cli, /no active session is bound to/);
  assert.match(cli, /registry\.todo_store\(\)\.load\(c\.todos\.clone\(\)\)/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /vflag\("--session"\)/);
  assert.match(completions, /flag\("--continue"\)/);
});

/* Round 55: `boc mcp remove` uninstalls from both files,
 * preview by default; sign-in tokens kept unless
 * --forget-sign-in (keyring probed first, preview never reads
 * it). CLI-only — no desktop-UI uninstall surface yet, and the
 * README must say so rather than imply the catalog card does it. */
test("mcp remove contract: preview first, both files, sign-in explicit", () => {
  const mcpCore = read("crates/core/src/mcp.rs");
  const keyring = read("crates/core/src/keyring_store.rs");
  assert.match(mcpCore, /pub fn remove_installed\(/);
  assert.match(mcpCore, /a broken \*file\*|broken \*file\*/);
  assert.match(keyring, /pub fn has_mcp_sign_in\(/);
  assert.match(cli, /McpArgs::Remove/);
  assert.match(cli, /remove_installed\(cfg_dir, &id, !yes\)/);
  assert.match(cli, /OsKeyringStore::probe\(\)/);
  assert.match(cli, /--dry-run and --yes contradict each other/);
  assert.match(cli, /--forget-sign-in only applies to `boc mcp remove`/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /"remove",\n\s+"Uninstall an installed server \(preview first\)"/);
  assert.match(completions, /flag\("--forget-sign-in"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc mcp remove/);
  assert.match(readme, /docs\/screenshots\/mcp-remove\.png/);
});

/* Round 56: `boc mcp check` probes installed servers
 * (initialize + tools/list only, never a tool call) through
 * the same client chat builds; disabled skipped in bulk,
 * probed once when named and left disabled; exit 1 on any
 * failure. CLI-only — no desktop-UI check surface yet. */
test("mcp check contract: probe only, disabled policy, exit gate", () => {
  assert.match(cli, /McpArgs::Check/);
  assert.match(cli, /probe_installed_mcp/);
  assert.match(cli, /installed_mcp_client\(&server, root, None\)/);
  assert.match(cli, /skipped_disabled/);
  assert.match(cli, /--timeout only applies to `boc mcp check|complete`/);
  assert.match(cli, /no tool was called/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /"check",\n\s+"Probe installed MCP servers/);
  assert.match(completions, /vflag\("--timeout"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc mcp check/);
  assert.match(readme, /docs\/screenshots\/mcp-check\.png/);
});

/* Round 57: `boc mcp add` installs a custom (non-catalog)
 * server without hand-editing mcp.json — stdio command after
 * -- verbatim, or remote --url with --oauth/--bearer-env;
 * secret values come from named env vars, never argv, and are
 * never printed; catalog/already-installed ids refused, never
 * overwritten. CLI-only — no desktop-UI add surface yet. */
test("mcp add contract: custom server, env-name secrets, no overwrite", () => {
  assert.match(cli, /McpArgs::Add/);
  assert.match(cli, /add_custom\(cfg_dir, &spec, dry_run\)/);
  assert.match(cli, /mcp_add_env_value/);
  assert.match(cli, /looks like NAME=value/);
  assert.match(cli, /--oauth only applies to `boc mcp add`/);
  const mcpCore = read("crates/core/src/mcp.rs");
  assert.match(mcpCore, /pub fn add_custom\(/);
  assert.match(mcpCore, /already installed \(named in/);
  assert.match(mcpCore, /one-click catalog entry/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /"add",\n\s+"Add a custom MCP server/);
  assert.match(completions, /vflag\("--bearer-env"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc mcp add/);
  assert.match(readme, /docs\/screenshots\/mcp-add\.png/);
});

/* Round 58: `boc chat --json` emits the turn as a JSONL event
 * stream on stdout (session line, every agent event as core
 * serializes it for the shell, result line last — failure
 * included); diagnostics stay on stderr, `--json` in the
 * prompt is verbatim text, duplicates refused by name. */
test("chat json contract: JSONL stream, result last, prompt literal", () => {
  assert.match(cli, /struct ChatJsonSink/);
  assert.match(cli, /fn chat_session_json\(/);
  assert.match(cli, /fn chat_result_json\(/);
  assert.match(cli, /"type": "permission_request"/);
  assert.match(cli, /"--json" => set_flag\(&mut parsed\.json/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /"chat",\n\s+"One agent turn \(current folder, or --cwd\)",\n\s+&\[\n\s+flag\("--json"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc chat --json/);
  assert.match(readme, /docs\/screenshots\/chat-json\.png/);
});

/* Round 59: `boc chat --prompt-file <path|->` reads the whole
 * prompt from a file or stdin instead of argv (no shell quoting,
 * no argv limits, prompt out of the process list); prompt words
 * beside it are refused, content is verbatim and validated
 * (UTF-8, 1 MiB cap, non-empty) before anything runs, and a
 * stdin prompt warns that a permission ask reads EOF and denies. */
test("prompt file contract: file/stdin prompt, no words beside it", () => {
  assert.match(cli, /"--prompt-file" => \{/);
  assert.match(cli, /fn load_chat_prompt\(/);
  assert.match(cli, /fn decode_prompt_bytes\(/);
  assert.match(cli, /MAX_PROMPT_FILE_BYTES: usize = 1024 \* 1024/);
  assert.match(cli, /unexpected prompt word \{word:\?\} beside --prompt-file/);
  assert.match(cli, /"prompt_source": prompt_origin\.0\.as_str\(\)/);
  assert.match(cli, /permission ask this turn will read EOF and deny/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /vflag\("--prompt-file"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc chat --prompt-file/);
  assert.match(readme, /docs\/screenshots\/prompt-file\.png/);
});

/* Round 60: `boc chat --dry-run` previews a turn — provider/
 * model/key source, mode/root, prompt source+expanded size,
 * mention outcomes, session create/continue, loaded context,
 * MCP would-connect list, permission posture — contacting,
 * spawning, running and storing nothing, echoing no content.
 * --json is one preview object; --worktree is refused. */
test("chat dry-run contract: preview only, nothing runs or stores", () => {
  assert.match(cli, /"--dry-run" => set_flag\(&mut parsed\.dry_run/);
  assert.match(cli, /--dry-run cannot combine with --worktree/);
  assert.match(cli, /fn dry_run_mcp_action\(/);
  assert.match(cli, /fn render_chat_dry_run\(/);
  assert.match(cli, /"contacted_model": false/);
  assert.match(cli, /"stored_session": false/);
  assert.match(cli, /a preview will not/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /flag\("--dry-run"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc chat --dry-run/);
  assert.match(readme, /docs\/screenshots\/chat-dry-run\.png/);
});

/* Round 61: `boc chat --max-steps <n>` / `--timeout <secs>` bound
 * an unattended turn — the step cap was fixed and invisible (25)
 * and there was no wall-clock limit at all. Core deadline drops
 * the in-flight call; preview and --json session line report the
 * effective budget; bad budgets refused by name. */
test("chat budget contract: step cap + wall-clock deadline", () => {
  assert.match(cli, /"--max-steps" => \{/);
  assert.match(cli, /"--timeout" => \{/);
  assert.match(cli, /fn parse_chat_max_steps\(/);
  assert.match(cli, /fn parse_chat_timeout\(/);
  assert.match(cli, /fn chat_budget_json\(/);
  assert.match(cli, /with_timeout\(std::time::Duration::from_secs\(secs\)\)/);
  const agent = read("crates/core/src/agent.rs");
  assert.match(agent, /pub const DEFAULT_MAX_STEPS: usize = 25;/);
  assert.match(agent, /pub fn with_timeout\(/);
  assert.match(agent, /agent turn timed out after/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /vflag\("--max-steps"\)/);
  assert.match(completions, /vflag\("--timeout"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc chat --max-steps/);
  assert.match(readme, /docs\/screenshots\/chat-budget\.png/);
});

/* Round 62: `boc chat --retries <n>` — transient provider
 * failures (408/429/5xx/connect, before any content streams)
 * retry with backoff + Retry-After instead of failing the turn
 * on the first free-lane rate limit. Opt-in (default 0), each
 * retry announced as a `retrying` event, mid-stream failures
 * never retried. */
test("chat retries contract: opt-in transient-failure retries", () => {
  assert.match(cli, /"--retries" => \{/);
  assert.match(cli, /fn parse_chat_retries\(/);
  assert.match(cli, /with_retries\(chat\.retries\.unwrap_or\(0\)\)/);
  assert.match(cli, /AgentEvent::Retrying \{/);
  const provider = read("crates/core/src/provider.rs");
  assert.match(provider, /pub const MAX_PROVIDER_RETRIES: usize = 5;/);
  assert.match(provider, /pub struct RetryPolicy \{/);
  assert.match(provider, /fn retryable_status\(/);
  assert.match(provider, /fn parse_retry_after\(/);
  assert.match(provider, /StreamEvent::Retrying \{/);
  const agent = read("crates/core/src/agent.rs");
  assert.match(agent, /pub fn with_retries\(/);
  assert.match(agent, /Retrying \{/);
  // UI renders the wait instead of looking hung; the shell
  // forwards unknown-to-it agent events generically.
  assert.match(app, /case "retrying": \{/);
  assert.match(app, /Provider busy \(/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /vflag\("--retries"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc chat --retries/);
  assert.match(readme, /docs\/screenshots\/chat-retries\.png/);
});

/* Round 63: sampling controls — `boc chat --temperature <0-2>`
 * / `--max-output-tokens <n>`, standing defaults in config.json
 * (`boc config set temperature|max_output_tokens`), honoured by
 * the desktop shell too. Opt-in only: unset sends neither field
 * (provider defaults apply; models that reject a field keep
 * working). Core could always send both; nothing could set
 * them before this round. */
test("chat sampling contract: opt-in temperature + output cap", () => {
  assert.match(cli, /"--temperature" => \{/);
  assert.match(cli, /"--max-output-tokens" => \{/);
  assert.match(cli, /fn parse_chat_temperature\(/);
  assert.match(cli, /fn parse_chat_max_output_tokens\(/);
  assert.match(cli, /with_sampling\(sampling\.params\.clone\(\)\)/);
  const provider = read("crates/core/src/provider.rs");
  assert.match(provider, /pub const MAX_TEMPERATURE: f32 = 2\.0;/);
  assert.match(provider, /pub const MAX_OUTPUT_TOKENS: u32 = 1_000_000;/);
  assert.match(provider, /pub struct SamplingParams \{/);
  assert.match(provider, /pub fn validate_temperature\(/);
  const config = read("crates/core/src/config.rs");
  assert.match(config, /pub temperature: Option<f32>,/);
  assert.match(config, /pub max_output_tokens: Option<u32>,/);
  assert.match(config, /"temperature",\n {4}"top_p",\n {4}"top_k",\n {4}"min_p",\n {4}"frequency_penalty",\n {4}"presence_penalty",\n {4}"max_output_tokens",/);
  const agent = read("crates/core/src/agent.rs");
  assert.match(agent, /pub fn with_sampling\(/);
  // The shell honours the config defaults (no per-turn UI
  // control yet); it is uncompiled on the dev VM, so this
  // contract assertion is the check that exists.
  const shell = read("src-tauri/src/main.rs");
  assert.match(shell, /with_sampling\(sampling\.params\.clone\(\)\)/); /* round 277: turn sampling kept for child planning */
  assert.match(shell, /SamplingParams::resolve\(/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /vflag\("--temperature"\)/);
  assert.match(completions, /vflag\("--max-output-tokens"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc chat --temperature/);
  assert.match(readme, /docs\/screenshots\/chat-sampling\.png/);
});

/* Round 64: per-turn tool allowlist — `boc chat --tools <a,b>`
 * (repeatable, exact names) / `--no-tools`. Only named tools
 * are registered (absent, not hidden); unknown names and
 * plan-mode mutating names refuse by name; an allowlist naming
 * no MCP tool connects no MCP server; subagent children
 * inherit the filter. CLI-only; no desktop-UI surface yet. */
test("chat tools contract: per-turn tool allowlist", () => {
  assert.match(cli, /"--tools" => \{/);
  assert.match(cli, /"--no-tools" => set_flag/);
  assert.match(cli, /fn parse_chat_tools\(/);
  assert.match(cli, /fn validate_chat_tools\(/);
  assert.match(cli, /registry\.retain_only\(names\)/);
  /* Round 217: the child allowlist is computed first (tool
   * filter narrowed by the agent's `tools:` map) and then
   * applied, so the old inline call shape is gone. */
  assert.match(cli, /let child_allowlist = match \(&tool_filter, &chat\.loaded_agent\)/);
  assert.match(cli, /task_tool\.with_tool_filter\(allowlist\)/);
  assert.match(cli, /skipped_tool_filter/);
  const tools = read("crates/core/src/tools.rs");
  assert.match(tools, /pub fn retain_only\(/);
  assert.match(tools, /pub fn unknown_names\(/);
  const subagent = read("crates/core/src/subagent.rs");
  assert.match(subagent, /pub fn with_tool_filter\(/);
  assert.match(subagent, /registry\.retain_only\(filter\)/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /vflag\("--tools"\)/);
  assert.match(completions, /flag\("--no-tools"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc chat --tools/);
  assert.match(readme, /docs\/screenshots\/chat-tools\.png/);
});

/* Round 65: reproducibility seed — `boc chat --seed <n>`
 * (0-2147483647), standing default in config.json
 * (`boc config set seed <n>`), honoured by the desktop shell
 * too. Opt-in only: unset sends no `seed` field. A seed asks
 * the provider for reproducible sampling; it does not
 * guarantee identical replies, and an endpoint without seed
 * support may ignore or reject it — never sent unasked. */
test("chat seed contract: opt-in reproducibility seed", () => {
  assert.match(cli, /"--seed" => \{/);
  assert.match(cli, /fn parse_chat_seed\(/);
  assert.match(cli, /seed: chat\.seed,/);
  assert.match(cli, /seed: config\.seed,/);
  const provider = read("crates/core/src/provider.rs");
  assert.match(provider, /pub const MAX_SEED: i64 = 2_147_483_647;/);
  assert.match(provider, /pub fn validate_seed\(/);
  assert.match(provider, /pub seed: Option<i64>,/);
  assert.match(provider, /body\["seed"\] = json!\(seed\);/);
  const config = read("crates/core/src/config.rs");
  assert.match(config, /pub seed: Option<i64>,/);
  assert.match(config, /"max_output_tokens",\n {4}"seed",/);
  const agent = read("crates/core/src/agent.rs");
  assert.match(agent, /pub fn with_seed\(/);
  assert.match(agent, /self\.seed = sampling\.seed;/);
  // The shell honours the config default (no per-turn UI
  // control yet); uncompiled on the dev VM, contract-checked.
  const shell = read("src-tauri/src/main.rs");
  assert.match(shell, /seed: config\.seed,/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /vflag\("--seed"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc chat --seed/);
  assert.match(readme, /docs\/screenshots\/chat-seed\.png/);
});

/* Round 66: reasoning effort — `boc chat --reasoning-effort
 * <minimal|low|medium|high>`, standing default in config.json
 * (`boc config set reasoning_effort <level>`), honoured by
 * the desktop shell too. Opt-in only: unset sends no
 * `reasoning_effort` field. A level asks how much reasoning
 * to spend; what it changes is the provider/model's
 * business, and a non-reasoning model may ignore or reject
 * it — never sent unasked. */
test("chat reasoning-effort contract: opt-in reasoning level", () => {
  assert.match(cli, /"--reasoning-effort" => \{/);
  assert.match(cli, /fn parse_chat_reasoning_effort\(/);
  assert.match(cli, /reasoning_effort: chat\.reasoning_effort,/);
  assert.match(cli, /parse_config_reasoning_effort\(config\.reasoning_effort\.as_deref\(\)\)/);
  const provider = read("crates/core/src/provider.rs");
  assert.match(provider, /pub enum ReasoningEffort \{/);
  assert.match(provider, /pub fn parse_reasoning_effort\(/);
  assert.match(provider, /pub reasoning_effort: Option<ReasoningEffort>,/);
  assert.match(provider, /body\["reasoning_effort"\] = json!\(effort\.as_str\(\)\);/);
  const config = read("crates/core/src/config.rs");
  assert.match(config, /pub reasoning_effort: Option<String>,/);
  assert.match(config, /"seed",\n {4}"reasoning_effort",/);
  const agent = read("crates/core/src/agent.rs");
  assert.match(agent, /pub fn with_reasoning_effort\(/);
  assert.match(agent, /self\.reasoning_effort = sampling\.reasoning_effort;/);
  // The shell honours the config default (no per-turn UI
  // control yet); uncompiled on the dev VM, contract-checked.
  const shell = read("src-tauri/src/main.rs");
  assert.match(shell, /parse_config_reasoning_effort\(config\.reasoning_effort\.as_deref\(\)\)/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /vflag\("--reasoning-effort"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc chat --reasoning-effort/);
  assert.match(readme, /docs\/screenshots\/chat-reasoning\.png/);
});

/* Round 67: appended system prompt — `boc chat
 * --append-system-prompt <text>` / `--append-system-prompt-file
 * <path>`, repeatable in argv order, appended after the loaded
 * project context for this turn only, propagated to subagent
 * children, never stored in the session. Append, never
 * replace: plan mode and the permission gate are unchanged.
 * CLI-only; no desktop-UI control yet. */
test("chat append-system-prompt contract: per-turn extra instructions", () => {
  assert.match(cli, /"--append-system-prompt" => \{/);
  assert.match(cli, /"--append-system-prompt-file" => \{/);
  assert.match(cli, /fn load_appended_system_prompts\(/);
  assert.match(cli, /fn appended_system_prompt_section\(/);
  assert.match(cli, /load_appended_system_prompts\(&mut chat\)\?;/);
  assert.match(cli, /"appended_system_prompt_count": appended_system_prompt\["count"\]/);
  assert.match(cli, /appended_system_prompt_section\(\s*&chat\.loaded_appended_system_prompts\s*\)/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /vflag\("--append-system-prompt"\)/);
  assert.match(completions, /vflag\("--append-system-prompt-file"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc chat --append-system-prompt/);
  assert.match(readme, /docs\/screenshots\/chat-append-system\.png/);
});

/* Round 68: tool denylist — `boc chat --exclude-tools <a,b>`
 * (repeatable): everything except the named tools, for
 * unattended turns that must never get bash/web without
 * naming a full allowlist (which would silently omit MCP
 * tools). Excluded tools are absent, a typo refuses by name,
 * MCP exclusions validate after connect and refuse with
 * --plan/--no-mcp, children inherit it. CLI-only; no
 * desktop-UI control yet. */
test("chat exclude-tools contract: per-turn tool denylist", () => {
  assert.match(cli, /"--exclude-tools" => \{/);
  assert.match(cli, /enum ChatToolFilter \{/);
  assert.match(cli, /fn child_allowlist\(/);
  assert.match(cli, /registry\.retain_excluding\(names\)/);
  assert.match(cli, /"tools_mode": tools\["mode"\]/);
  assert.match(cli, /"tools_excluded": tools\["excluded"\]/);
  const tools = read("crates/core/src/tools.rs");
  assert.match(tools, /pub fn retain_excluding\(/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /vflag\("--exclude-tools"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc chat --exclude-tools/);
  assert.match(readme, /docs\/screenshots\/chat-exclude-tools\.png/);
});

test("chat no-save contract: ephemeral turn", () => {
  assert.match(cli, /"--no-save" => set_flag\(&mut parsed\.no_save/);
  assert.match(cli, /SessionStore::open_in_memory\(\)/);
  assert.match(cli, /"--no-save contradicts --session\/--continue/);
  assert.match(cli, /"--no-save contradicts --worktree/);
  assert.match(cli, /"action": "ephemeral"/);
  assert.match(cli, /"saved": saved/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /flag\("--no-save"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc chat --no-save/);
  assert.match(readme, /docs\/screenshots\/chat-no-save\.png/);
});

/* Round 70: turn root — `boc chat --cwd <path>` roots the
 * turn at another folder without cd-ing there: session
 * binding, mentions, context discovery, tools and the
 * --continue lookup follow it; contradicts --session;
 * relative prompt/image paths stay process-folder relative.
 * CLI-only; the desktop app picks its project folder in UI. */
test("chat cwd contract: explicit turn root", () => {
  assert.match(cli, /"--cwd" => \{/);
  assert.match(cli, /fn resolve_chat_cwd\(/);
  assert.match(cli, /"--cwd contradicts --session/);
  assert.match(cli, /"root_source": root_source/);
  assert.match(cli, /fn chat_root_source\(/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /vflag\("--cwd"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc chat --cwd/);
  assert.match(readme, /docs\/screenshots\/chat-cwd\.png/);
});

/* Round 71: named session — `boc chat --title <title>` names
 * the new session instead of titling it with the prompt's
 * first 60 chars (or the worktree name); contradicts
 * --session/--continue/--no-save; preview/JSON report title
 * + title_source, prompt-derived value never echoed.
 * CLI-only; the desktop app renames in its sidebar. */
test("chat title contract: named new session", () => {
  assert.match(cli, /"--title" => \{/);
  assert.match(cli, /fn new_chat_session_title\(/);
  assert.match(cli, /"--title contradicts --session\/--continue/);
  assert.match(cli, /"--title contradicts --no-save/);
  assert.match(cli, /"title_source": title_source/);
  const sessions = read("crates/core/src/sessions.rs");
  assert.match(sessions, /pub fn validate_session_title\(/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /vflag\("--title"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc chat --title/);
  assert.match(readme, /docs\/screenshots\/chat-title\.png/);
});

/* Round 72: fork-and-run — `boc chat --fork <id-or-prefix>`
 * branches an existing session and runs the turn in the
 * fork, original untouched; archived sources may be forked,
 * --title names the fork, contradicts
 * --session/--continue/--worktree/--cwd/--no-save;
 * preview/JSON report forked_from, derived title withheld.
 * CLI-only; the desktop app forks from its sidebar. */
test("chat fork contract: branch and run in the fork", () => {
  assert.match(cli, /"--fork" => \{/);
  assert.match(cli, /fn resolve_prior_session\(/);
  assert.match(cli, /"--fork contradicts --session\/--continue/);
  assert.match(cli, /"--fork contradicts --worktree/);
  assert.match(cli, /"--fork contradicts --cwd/);
  assert.match(cli, /"--fork contradicts --no-save/);
  assert.match(cli, /"forked_from": forked_from/);
  assert.match(cli, /"action": "fork"/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /vflag\("--fork"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc chat --fork/);
  assert.match(readme, /docs\/screenshots\/chat-fork\.png/);
});

/* Round 73: branch from earlier — `boc chat --fork <id>
 * --upto <n>` carries only the first n messages into the
 * fork and runs there; truncated forks drop the task
 * list, past-the-end and tool-call-stranding boundaries
 * refuse at resolution, --upto without --fork refuses;
 * preview/JSON report fork_upto. CLI-only. */
test("chat fork upto contract: branch from an earlier message", () => {
  assert.match(cli, /"--upto" => \{/);
  assert.match(cli, /"--upto only applies with --fork/);
  assert.match(cli, /fn validate_fork_upto\(/);
  assert.match(cli, /would strand the tool call/);
  assert.match(cli, /"fork_upto": fork_upto/);
  assert.match(cli, /"dropped_messages":/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /vflag\("--upto"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc chat --fork <id-or-prefix> --upto/);
  assert.match(readme, /docs\/screenshots\/chat-fork-upto\.png/);
});

/* Round 74: deny asks — `boc chat --deny-asks` answers every
 * permission ask decision with Deny immediately (no stdin
 * prompt, never blocks), while persisted allow/deny rules
 * still decide first; contradicts --yes, preview/JSON report
 * deny_asks + ask_behavior. CLI-only. */
test("chat deny-asks contract: safe unattended posture", () => {
  assert.match(cli, /"--deny-asks" =>/);
  assert.match(cli, /"--yes and --deny-asks contradict/);
  assert.match(cli, /fn chat_ask_outcome\(/);
  assert.match(cli, /fn chat_ask_behavior\(/);
  assert.match(cli, /"deny_asks": permissions\["deny_asks"\]/);
  assert.match(cli, /ask decisions denied without prompting/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /flag\("--deny-asks"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc chat --deny-asks/);
  assert.match(readme, /docs\/screenshots\/chat-deny-asks\.png/);
});

/* Round 75: nucleus sampling — `boc chat --top-p <0-1>` sends
 * the OpenAI-compatible `top_p` cutoff on every provider
 * call; `top_p` in config.json (ninth settable scalar) is a
 * standing default the shell honours too, flag wins.
 * Opt-in only: unset sends no field. Preview/JSON report
 * top_p + top_p_source. */
test("chat top-p contract: nucleus sampling cutoff", () => {
  assert.match(cli, /"--top-p" => \{/);
  assert.match(cli, /fn parse_chat_top_p\(/);
  assert.match(cli, /"top_p",\n {12}"top_p_source",/);
  const provider = read("crates/core/src/provider.rs");
  assert.match(provider, /pub fn validate_top_p\(/);
  assert.match(provider, /pub const MAX_TOP_P: f32 = 1\.0;/);
  assert.match(provider, /body\["top_p"\]/);
  const config = read("crates/core/src/config.rs");
  assert.match(config, /pub top_p: Option<f32>,/);
  assert.match(config, /"temperature",\n {4}"top_p",/);
  const shell = read("src-tauri/src/main.rs");
  assert.match(shell, /top_p: config\.top_p,/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /vflag\("--top-p"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc chat --top-p/);
  assert.match(readme, /docs\/screenshots\/chat-top-p\.png/);
});

/* Round 76: repetition penalties — `boc chat
 * --frequency-penalty <-2..2>` / `--presence-penalty
 * <-2..2>` send the OpenAI-compatible penalty fields on
 * every provider call; config.json keys (tenth/eleventh
 * settable scalars) are standing defaults the shell
 * honours too, flags win field by field. Opt-in only:
 * unset sends no field. Preview/JSON report value+source
 * for both. */
test("chat penalties contract: frequency + presence penalties", () => {
  assert.match(cli, /"--frequency-penalty" => \{/);
  assert.match(cli, /"--presence-penalty" => \{/);
  assert.match(cli, /fn parse_chat_frequency_penalty\(/);
  assert.match(cli, /fn parse_chat_presence_penalty\(/);
  assert.match(cli, /"frequency_penalty",\n {12}"frequency_penalty_source",/);
  assert.match(cli, /"presence_penalty",\n {12}"presence_penalty_source",/);
  const provider = read("crates/core/src/provider.rs");
  assert.match(provider, /pub fn validate_frequency_penalty\(/);
  assert.match(provider, /pub fn validate_presence_penalty\(/);
  assert.match(provider, /pub const MIN_PENALTY: f32 = -2\.0;/);
  assert.match(provider, /pub const MAX_PENALTY: f32 = 2\.0;/);
  assert.match(provider, /body\["frequency_penalty"\]/);
  assert.match(provider, /body\["presence_penalty"\]/);
  const config = read("crates/core/src/config.rs");
  assert.match(config, /pub frequency_penalty: Option<f32>,/);
  assert.match(config, /pub presence_penalty: Option<f32>,/);
  assert.match(config, /"top_p",\n {4}"top_k",\n {4}"min_p",\n {4}"frequency_penalty",\n {4}"presence_penalty",/);
  const shell = read("src-tauri/src/main.rs");
  assert.match(shell, /frequency_penalty: config\.frequency_penalty,/);
  assert.match(shell, /presence_penalty: config\.presence_penalty,/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /vflag\("--frequency-penalty"\)/);
  assert.match(completions, /vflag\("--presence-penalty"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc chat --frequency-penalty/);
  assert.match(readme, /docs\/screenshots\/chat-penalties\.png/);
});

/* Round 77: parallel tool calls — `boc chat
 * --parallel-tool-calls <true|false>` asks whether the
 * model may emit several tool calls in one completion
 * (false = one at a time); `parallel_tool_calls` in
 * config.json (twelfth settable scalar, false stored —
 * distinct from absent) is a standing default the shell
 * honours too, flag wins. Opt-in only: unset sends no
 * field, and the field rides only calls that offer tools.
 * A request, not local enforcement. Preview/JSON report
 * value+source. */
test("chat parallel-tool-calls contract: one call at a time", () => {
  assert.match(cli, /"--parallel-tool-calls" => \{/);
  assert.match(cli, /fn parse_chat_parallel_tool_calls\(/);
  assert.match(cli, /"parallel_tool_calls",\n {12}"parallel_tool_calls_source",/);
  const provider = read("crates/core/src/provider.rs");
  assert.match(provider, /pub fn parse_parallel_tool_calls\(/);
  assert.match(provider, /body\["parallel_tool_calls"\]/);
  const config = read("crates/core/src/config.rs");
  assert.match(config, /pub parallel_tool_calls: Option<bool>,/);
  assert.match(config, /"reasoning_effort",\n {4}"parallel_tool_calls",/);
  const shell = read("src-tauri/src/main.rs");
  assert.match(shell, /parallel_tool_calls: config\.parallel_tool_calls,/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /vflag\("--parallel-tool-calls"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc chat --parallel-tool-calls/);
  assert.match(readme, /docs\/screenshots\/chat-parallel-tool-calls\.png/);
});

/* Round 78: stop sequences — `boc chat --stop <seq>`
 * (repeatable, up to four) names delimiters asking the
 * provider to halt generation; `stop_sequences` in
 * config.json (thirteenth settable key, a JSON array) is
 * a standing default the shell honours too, and a flag
 * list replaces it whole. Opt-in only: unset sends no
 * `stop` field; the array rides every provider call.
 * Whether generation halts is the provider's business.
 * Preview/JSON report values+source. */
test("chat stop contract: halt-at-delimiter sequences", () => {
  assert.match(cli, /"--stop" => \{/);
  assert.match(cli, /validate_stop_sequences\(&parsed\.stop_sequences\)/);
  assert.match(cli, /"stop_sequences",\n {12}"stop_sequences_source",/);
  const provider = read("crates/core/src/provider.rs");
  assert.match(provider, /pub fn validate_stop_sequences\(/);
  assert.match(provider, /body\["stop"\]/);
  const config = read("crates/core/src/config.rs");
  assert.match(config, /pub stop_sequences: Option<Vec<String>>,/);
  assert.match(config, /"parallel_tool_calls",\n {4}"stop_sequences",/);
  const shell = read("src-tauri/src/main.rs");
  assert.match(shell, /stop_sequences: config\.stop_sequences\.clone\(\),/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /vflag\("--stop"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc chat --stop/);
  assert.match(readme, /docs\/screenshots\/chat-stop\.png/);
});

/* Round 79: response format — `boc chat
 * --response-format <text|json>` asks for a reply shape
 * a script can parse (sent as response_format
 * {"type":"text"|"json_object"}; no json_schema form);
 * `response_format` in config.json (fourteenth settable
 * key, thirteenth scalar; text stored, distinct from
 * absent) is a standing default the shell honours too,
 * flag wins. Opt-in only: unset sends no field. Rides
 * agent steps and subagent children, never compaction
 * summaries (chat_plain keeps them prose). Whether the
 * reply parses is the provider's business.
 * Preview/JSON report value+source. */
test("chat response-format contract: text or JSON reply shape", () => {
  assert.match(cli, /"--response-format" => \{/);
  assert.match(cli, /fn parse_chat_response_format\(/);
  assert.match(cli, /"response_format",\n {12}"response_format_source",/);
  const provider = read("crates/core/src/provider.rs");
  assert.match(provider, /pub fn parse_response_format\(/);
  assert.match(provider, /body\["response_format"\]/);
  const agent = read("crates/core/src/agent.rs");
  assert.match(agent, /async fn chat_plain\(/);
  assert.match(agent, /self\.provider\.chat_plain_with_usage\(&prompt\)/); // round 272
  const config = read("crates/core/src/config.rs");
  assert.match(config, /pub response_format: Option<String>,/);
  assert.match(config, /"stop_sequences",\n {4}"response_format",/);
  const shell = read("src-tauri/src/main.rs");
  assert.match(shell, /parse_config_response_format\(config\.response_format\.as_deref\(\)\)/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /vflag\("--response-format"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc chat --response-format/);
  assert.match(readme, /docs\/screenshots\/chat-response-format\.png/);
});

/* Round 80: tool choice — `boc chat --tool-choice
 * <auto|none|required>` asks whether the model may,
 * must not, or must call a tool (sent as tool_choice
 * beside offered tools; until now hardcoded "auto"; no
 * specific-function form); `tool_choice` in config.json
 * (fifteenth settable key, fourteenth scalar; auto
 * stored, distinct from absent) is a standing default
 * the shell honours too, flag wins. Unset keeps the
 * legacy "auto" beside offered tools; no tools, no
 * field; a non-auto choice contradicts --no-tools.
 * A request, not enforcement. Preview/JSON report
 * value+source. */
test("chat tool-choice contract: may, must not, or must call a tool", () => {
  assert.match(cli, /"--tool-choice" => \{/);
  assert.match(cli, /fn parse_chat_tool_choice\(/);
  assert.match(cli, /fn validate_chat_tool_choice\(/);
  assert.match(cli, /"tool_choice",\n {12}"tool_choice_source",/);
  const provider = read("crates/core/src/provider.rs");
  assert.match(provider, /pub fn parse_tool_choice\(/);
  assert.match(provider, /body\["tool_choice"\]/);
  const config = read("crates/core/src/config.rs");
  assert.match(config, /pub tool_choice: Option<String>,/);
  assert.match(config, /"response_format",\n {4}"tool_choice",/);
  const shell = read("src-tauri/src/main.rs");
  assert.match(shell, /parse_config_tool_choice\(config\.tool_choice\.as_deref\(\)\)/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /vflag\("--tool-choice"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc chat --tool-choice/);
  assert.match(readme, /docs\/screenshots\/chat-tool-choice\.png/);
});

/* Round 81: top-k — `boc chat --top-k <n>` (1-1000)
 * keeps only the n most likely tokens, then samples
 * (sent as top_k on every call; not in the OpenAI spec,
 * so strict endpoints may reject it — opt-in only,
 * unset sends no field, zero refused because endpoints
 * disagree on whether it disables the pool);
 * `top_k` in config.json (sixteenth settable key,
 * fifteenth scalar) is a standing default the shell
 * honours too, flag wins field by field. Preview/JSON
 * report value+source. */
test("chat top-k contract: candidate-pool size, opt-in only", () => {
  assert.match(cli, /"--top-k" => \{/);
  assert.match(cli, /fn parse_chat_top_k\(/);
  assert.match(cli, /"top_k",\n {12}"top_k_source",/);
  const provider = read("crates/core/src/provider.rs");
  assert.match(provider, /pub fn validate_top_k\(/);
  assert.match(provider, /body\["top_k"\]/);
  const config = read("crates/core/src/config.rs");
  assert.match(config, /pub top_k: Option<u32>,/);
  assert.match(config, /"top_p",\n {4}"top_k",/);
  const shell = read("src-tauri/src/main.rs");
  assert.match(shell, /top_k: config\.top_k,/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /vflag\("--top-k"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc chat --top-k/);
  assert.match(readme, /docs\/screenshots\/chat-top-k\.png/);
});

/* Round 82: min-p — `boc chat --min-p <above 0 to 1>`
 * drops tokens below that fraction of the best token's
 * probability, then samples (sent as min_p on every
 * call; not in the OpenAI spec, so strict endpoints may
 * reject it — opt-in only, unset sends no field, zero
 * refused because it would disable the floor, which
 * unset spells); `min_p` in config.json (seventeenth
 * settable key, sixteenth scalar) is a standing default
 * the shell honours too, flag wins field by field.
 * Preview/JSON report value+source. */
test("chat min-p contract: relative-probability floor, opt-in only", () => {
  assert.match(cli, /"--min-p" => \{/);
  assert.match(cli, /fn parse_chat_min_p\(/);
  assert.match(cli, /"min_p",\n {12}"min_p_source",/);
  const provider = read("crates/core/src/provider.rs");
  assert.match(provider, /pub fn validate_min_p\(/);
  assert.match(provider, /body\["min_p"\]/);
  const config = read("crates/core/src/config.rs");
  assert.match(config, /pub min_p: Option<f32>,/);
  assert.match(config, /"top_k",\n {4}"min_p",/);
  const shell = read("src-tauri/src/main.rs");
  assert.match(shell, /min_p: config\.min_p,/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /vflag\("--min-p"\)/);
  const readme = read("README.md");
  assert.match(readme, /boc chat --min-p/);
  assert.match(readme, /docs\/screenshots\/chat-min-p\.png/);
});

/* Round 83: Experiential Labs free preset — static model
 * with published limits, user's own key (env/keyring/
 * config, never bundled), reasoning low/high/max only
 * (minimal/medium refused by the core guard in CLI and
 * shell; provider strips as wire-safety net), and
 * parallel_tool_calls never sent to this preset. */
test("experiential labs preset contract: limits, guard, picker", () => {
  const provider = read("crates/core/src/provider.rs");
  assert.match(provider, /EXPERIENTIAL_LABS_PRESET_ID: &str = "experiential-labs"/);
  assert.match(provider, /https:\/\/api\.experientiallabs\.ai\/v1/);
  assert.match(provider, /deepseek-v4\.1-flash-1214-uncensored:free/);
  assert.match(provider, /Experiential Labs DeepSeek V4\.1 Flash 1214 Abliterated/);
  assert.match(provider, /655_360/);
  assert.match(provider, /128_000/);
  assert.match(provider, /EXPERIENTIAL_LABS_REASONING_EFFORTS: &\[&str\] = &\["low", "high", "max"\]/);
  assert.match(provider, /pub fn guard_sampling_for_preset\(/);
  assert.match(provider, /pub fn strip_sampling_for_preset\(/);
  assert.match(provider, /"max" => Ok\(ReasoningEffort::Max\)/);
  const agent = read("crates/core/src/agent.rs");
  assert.match(agent, /EXPERIENTIAL_LABS_PRESET_ID/);
  // CLI and shell both run the guard before a turn.
  assert.match(cli, /guard_sampling_for_preset\(&resolved\.preset\.id, &mut sampling\)/);
  assert.match(shell, /guard_sampling_for_preset\(&preset\.id, &mut sampling\)\?/);
  // DEMO picker + Settings key list mirror the preset,
  // with limits; no key value anywhere in the UI.
  assert.match(app, /experiential-labs::deepseek-v4\.1-flash-1214-uncensored:free/);
  assert.match(app, /context: 655360, max_output_tokens: 128000/);
  assert.match(app, /\["experiential-labs", "Experiential Labs", "EXPERIENTIAL_LABS_API_KEY"\]/);
  const readme = read("README.md");
  assert.match(readme, /experiential-labs/);
  assert.match(readme, /docs\/screenshots\/experiential-labs\.png/);
});
