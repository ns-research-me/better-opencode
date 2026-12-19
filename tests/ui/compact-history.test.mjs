/* Round 92 manual compaction: /compact in the app and
 * `boc sessions compact-history` in the CLI share core
 * compact_messages_manual (offline extractive summary, system +
 * recent tail kept, would-not-shrink refused). Static contract
 * checks (the Tauri shell cannot compile on the dev VM): preview
 * before confirm, busy refusal, DEMO labelled simulated, and the
 * CLI verb distinct from the database-disk `sessions compact`.
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const app = read("ui/app.js");
const html = read("ui/index.html");
const core = read("crates/core/src/compaction.rs");
const cli = read("crates/cli/src/main.rs");
const shell = read("src-tauri/src/main.rs");

test("core: manual compaction ignores the threshold, refuses no-gain", () => {
  assert.match(core, /pub fn compact_messages_manual/);
  assert.match(core, /pub const MANUAL_KEEP_RECENT: usize = 6/);
  assert.match(core, /WouldNotShrink/);
  assert.match(core, /NothingToSummarize/);
  /* The old explain-only /compact is gone everywhere. */
  assert.ok(!app.includes("There is no manual compact to run"));
});

test("app: /compact previews, confirms with numbers, then applies", () => {
  assert.match(app, /case "compact":/);
  assert.match(app, /async function compactSessionHistory\(options\)/);
  /* Preview is a dry run; apply only after the confirm. */
  const fn = app.slice(app.indexOf("async function compactSessionHistory(options)"));
  assert.ok(fn.indexOf("dryRun: true") < fn.indexOf("confirmDialog"));
  assert.ok(fn.indexOf("confirmDialog") < fn.indexOf("invokeArgs(false)"));
  /* Busy turns and session switches cannot be compacted under. */
  assert.match(fn, /state\.turnInFlight \|\| state\.sending/);
  assert.match(fn, /state\.activeSessionId !== sessionId/);
  /* Honest copy: offline summary, no model, permanent replace. */
  assert.match(app, /no model is contacted, nothing is billed/);
  assert.match(app, /backups and forks untouched/);
  /* Palette + slash autocomplete + Settings all offer it. */
  assert.match(app, /"Compact session history", "\/compact"/);
  assert.match(app, /compact: "Summarize older history/);
  assert.match(html, /<kbd>\/compact \[preview\] \[keep &lt;n&gt;\]<\/kbd>/);
  assert.match(html, /\/thinking \/compact \/details \/find \/remember \/connect \/variant \/effort \/language \/lang \/pin \/unpin \/archive \/unarchive \/delete \/stop \/permissions \/tasks \/todos \/search \/sidebar \/project \/folder \/worktree \/worktrees \/queue \/attach \/history \/notify \/tray \/update \/updates \/setup \/wizard \/onboarding \/voice \/status \/mode \/context \/drafts \/jump \/archived \/pinned\) and Markdown/);
});

test("shell: registered command, same core call, replace on apply", () => {
  assert.match(shell, /fn compact_session_history\(/);
  assert.match(shell, /compact_messages_manual\(messages, keep_recent\)/);
  assert.match(shell, /keep_recent\.unwrap_or\(MANUAL_KEEP_RECENT\)/);
  assert.match(shell, /compact_session_history,\n/);
  assert.match(shell, /replace_messages\(&session_id, &manual\.outcome\.messages\)/);
});

test("DEMO: simulated on the mock transcript, labelled", () => {
  assert.match(app, /case "compact_session_history":/);
  assert.match(app, /simulated: true/);
  assert.match(app, /DEMO: simulated on the mock transcript/);
  assert.match(app, /scene === "compact-history"/);
});

test("CLI: compact-history is dry-run first and not the disk compact", () => {
  assert.match(cli, /sessions compact-history <id> \[--keep <n>\] \[--yes\] \[--json\]/);
  assert.match(cli, /fn parse_compact_history_args/);
  assert.match(cli, /dry run — nothing was changed/);
  assert.match(cli, /"skip_reason": manual\.skip\.map/);
  /* The database-disk verb keeps its own name and meaning. */
  assert.match(cli, /sessions compact \[--yes\] \[--json\]/);
  const completions = read("crates/core/src/completions.rs");
  assert.match(completions, /"compact-history"/);
});
