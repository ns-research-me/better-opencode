/* Round 114 export format: /export [markdown|json] — the app
 * hardcoded Markdown even though the shell's export_session
 * already accepted a format and core renders the restorable
 * JSON envelope boc sessions import reads, so a backup from
 * the app meant dropping to the CLI. Now bare /export stays
 * Markdown, /export json writes the envelope through the
 * same native save dialog, unknown formats refuse unrepeated
 * and export nothing, and the DEMO/older-shell download
 * fallback builds the core envelope shape honestly (pin/
 * archive timestamps null, never fabricated, toast says so).
 * Parser + envelope builder exercised for real by extracting
 * them; wiring is static contract; the DEMO scene exercises
 * the real handler in check-ui.mjs. UI-only: no core/CLI/
 * shell change (shell still uncompiled on this VM — missing
 * webkit2gtk/gtk).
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
const shots = read("scripts/screenshots.mjs");
const core = read("crates/core/src/export.rs");

const helperSrc = app.slice(app.indexOf("function parseExportSlash"),
  app.indexOf("function mdFence"));
const { parse, envelope } = new Function(
  "const sessionProjectPath = (s) => (s && s.project_path) || null;\n" +
  helperSrc +
  "\nreturn { parse: parseExportSlash, envelope: sessionToJsonExport };")();

test("bare /export keeps the Markdown default", () => {
  assert.deepEqual(parse(""), { format: "markdown" });
  assert.deepEqual(parse("   "), { format: "markdown" });
  assert.deepEqual(parse(null), { format: "markdown" });
  assert.deepEqual(parse("markdown"), { format: "markdown" });
  assert.deepEqual(parse("md"), { format: "markdown" });
  assert.deepEqual(parse(".MD"), { format: "markdown" });
});

test("json is the restorable format, case/dot tolerant", () => {
  assert.deepEqual(parse("json"), { format: "json" });
  assert.deepEqual(parse(" JSON "), { format: "json" });
  assert.deepEqual(parse(".json"), { format: "json" });
});

test("unknown formats and extra words refuse unrepeated", () => {
  for (const arg of ["pdf", "notes", "json please", "--force",
      "sk-not-a-format"]) {
    const err = parse(arg).error;
    assert.match(err, /takes status, markdown \(the default\)/, arg);
    assert.match(err, /nothing was exported/, arg);
    assert.ok(!err.includes(arg), arg + " must not be repeated");
  }
});

test("fallback envelope is the core shape, nothing fabricated", () => {
  const env = envelope(
    { id: "s1", title: "Parser fix", project_path: "/p",
      worktree_repo: "/p", worktree_branch: "boc/x",
      pinned: true },
    [{ role: "user", content: "hi" }],
    [{ id: "t1", content: "do it", status: "pending",
       priority: "high" }],
    "2026-12-17T00:00:00Z");
  assert.equal(env.format, "better-opencode-session");
  assert.equal(env.version, 1);
  assert.equal(env.exported_at, "2026-12-17T00:00:00Z");
  assert.equal(env.session.title, "Parser fix");
  assert.equal(env.session.project_path, "/p");
  assert.equal(env.session.worktree_branch, "boc/x");
  /* DTO has no timestamps: null, never invented — even pinned. */
  assert.equal(env.session.pinned_at_ms, null);
  assert.equal(env.session.archived_at_ms, null);
  assert.equal(env.session.created_at_ms, null);
  assert.deepEqual(env.messages, [{ role: "user", content: "hi" }]);
  assert.equal(env.todos.length, 1);
  /* Pinned to core's constants so the shapes cannot drift. */
  assert.match(core, /EXPORT_FORMAT: &str = "better-opencode-session"/);
  assert.match(core, /EXPORT_VERSION: u64 = 1/);
});

test("native path passes the format to the shell command", () => {
  assert.match(app, /const args = \{ sessionId: session\.id, format: fmt \};/);
  assert.match(app, /if \(redacted\) args\.sanitize = true;/);
  assert.match(app, /invoke\("export_session", args\)/);
  assert.doesNotMatch(app, /format: "markdown" \}\)/);
  assert.match(app, /JSON is restorable: boc sessions import reads it/);
  assert.match(app, /Export cancelled/);
});

test("/export left the no-argument guard, handler parses rest", () => {
  const slashFn = app.slice(app.indexOf("function runBuiltinSlash(text) {"),
    app.indexOf("// ---------------------------------------------------------------- command palette"));
  /* Round 121: the round-104 guard is gone entirely (/undo /redo were last). */
  assert.doesNotMatch(app, /const NO_ARG_SLASH/);
  assert.match(slashFn, /case "export": \{/);
  /* Round 166: one shared runner owns the grammar. */
  assert.match(slashFn, /runExportSlash\(rest\)/);
  assert.match(app, /export: "Export this session — status, markdown \(default\) or json \(restorable\), --sanitize redacts via core \(native only; status works mid-turn, exporting waits\)"/);
});

test("palette and button keep Markdown, JSON is offered too", () => {
  assert.match(app, /"Export session as Markdown", "\/export", \(\) => exportSession\("markdown"\)/);
  assert.match(app, /"Export session as JSON \(restorable\)", "\/export json"/);
  assert.match(app, /\$\("export-session"\)\.addEventListener\("click", \(\) => exportSession\(\)\)/);
  assert.match(html, /\/export json for the restorable JSON/);
});

test("fallback honesty and Settings docs; DEMO scene listed", () => {
  assert.match(app, /Pin\/archive state is not carried by this fallback export/);
  assert.match(app, /DEMO mock transcript/);
  assert.match(html, /<kbd>\/export \[status\|markdown\|json\] \[--sanitize\]<\/kbd>/);
  assert.match(html, /restorable JSON envelope that <code>boc sessions import<\/code> reads back/);
  assert.match(html, /cannot carry pin\/archive state/);
  assert.match(app, /scene === "export-format"/);
  assert.match(app, /runBuiltinSlash\("\/export pdf"\)/);
  assert.match(app, /await exportSession\("json"\)/);
  assert.match(shots, /"search-slash", "export-format", "export-sanitize-desktop", "new-title", "resume-slash",\s*"mcp-slash", "diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});

test("round 271: summary travels in envelope, status and wiring", () => {
  const summary = { summary: "## Goal\nFix it.", model: "inferway/qwen/s",
    message_count: 2, updated_at_ms: 1700000000000, stale: true };
  const env = envelope({ id: "s1", title: "T" },
    [{ role: "user", content: "hi" }], [], "2026-12-18T00:00:00Z", summary);
  assert.equal(env.summary.summary, "## Goal\nFix it.");
  assert.equal(env.summary.model, "inferway/qwen/s");
  assert.equal(env.summary.message_count, 2);
  assert.equal(env.summary.updated_at_ms, 1700000000000);
  assert.equal(env.summary.stale, true);
  const bare = envelope({ id: "s1", title: "T" }, [], [],
    "2026-12-18T00:00:00Z");
  assert.equal(bare.summary, null);
  /* Fallback fetches show-only, older shell named;
   * native toast reports has_summary; core is the
   * authority the envelope mirrors. */
  assert.match(app, /invoke\("summarize_session",\s*\{ sessionId: session\.id, show: true \}\)/);
  assert.match(app, /cannot fetch a stored session summary/);
  assert.match(app, /res\.has_summary/);
  assert.match(app, /A stored session " \+\s*"summary \(\/summarize\) travels with both/);
  assert.match(core, /"summary": summary\.map/);
  assert.match(core, /## Session summary/);
  const shell = read("src-tauri/src/main.rs");
  assert.match(shell, /has_summary: bool/);
});
