/* Round 121 undo by typing: the stack holds up to 50
 * captured edits and the button showed the depth, but
 * undoing several meant clicking once per edit and /undo
 * refused every argument (round 104 — the last two
 * no-argument built-ins). Now /undo [count|all|status] and
 * /redo [count|all|status]: bare is the old single
 * undo/redo with its force dialog, a count/all runs
 * newest-first through the same backend, never forcing,
 * status reports and changes nothing. Parser + status text
 * exercised for real by extracting them; wiring is static
 * contract; the DEMO scene exercises the real handler in
 * check-ui.mjs. UI-only: no core/CLI/shell change (shell
 * still uncompiled on this VM — missing webkit2gtk/gtk).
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

const helperSrc = app.slice(app.indexOf("function parseUndoSlash"),
  app.indexOf("async function runUndoSlash"));
const { parseUndoSlash: parse, undoStatusText: status } =
  new Function(helperSrc + "\nreturn { parseUndoSlash, undoStatusText };")();

test("bare is one; count, all and status parse for both", () => {
  for (const redo of [false, true]) {
    assert.deepEqual(parse("", redo), { count: 1 });
    assert.deepEqual(parse("   ", redo), { count: 1 });
    assert.deepEqual(parse(null, redo), { count: 1 });
    assert.deepEqual(parse("1", redo), { count: 1 });
    assert.deepEqual(parse("3", redo), { count: 3 });
    assert.deepEqual(parse("50", redo), { count: 50 });
    assert.deepEqual(parse("all", redo), { all: true });
    assert.deepEqual(parse(" ALL ", redo), { all: true });
    assert.deepEqual(parse("status", redo), { status: true });
  }
});

test("out-of-range counts refuse, naming the 50 cap", () => {
  for (const bad of ["0", "51", "999999999999999999999"]) {
    const err = parse(bad, false).error;
    assert.match(err, /count must be 1–50/);
    assert.match(err, /at most 50 captured edits/);
    assert.match(err, /Nothing was done/);
    assert.ok(!err.includes(bad) || bad === "0",
      "the count must not be echoed back");
  }
});

test("unknown arguments refuse unrepeated, with usage", () => {
  for (const bad of ["typo", "draft words", "-1", "+3", "2.5",
      "3 edits", "--force", "list", "sk-secret-looking"]) {
    const err = parse(bad, true).error;
    assert.match(err, /\/redo does not know that argument/);
    assert.match(err, /Usage: \/redo \[count\|all\|status\]/);
    assert.match(err, /Nothing was done/);
    assert.ok(!err.includes(bad), "argument must not be echoed: " + bad);
  }
});

test("force refuses: forcing is asked per edit, never bulk", () => {
  const err = parse("force", false).error;
  assert.match(err, /\/undo force is not a thing/);
  assert.match(err, /never in bulk/);
  assert.match(err, /bare \/undo asks before/);
});

test("status text reports both stacks and the limits", () => {
  const text = status({ undo_depth: 3, redo_depth: 1,
    last_tool: "edit_file", last_path: "src/main.rs",
    next_redo_path: "src/parser.rs" });
  assert.match(text, /3 edit\(s\) to undo, next: edit_file on src\/main\.rs/);
  assert.match(text, /1 to redo, next: src\/parser\.rs/);
  assert.match(text, /shell changes are not captured/);
  assert.match(text, /restart clears it/);
  const empty = status({ undo_depth: 0, redo_depth: 0 });
  assert.match(empty, /nothing to undo; nothing to redo/);
});

test("handler: fresh depth, whole refusal, never forces", () => {
  const fn = app.slice(app.indexOf("async function runUndoSlash"),
    app.indexOf("/* Subagent child activity."));
  /* Count validated against a freshly fetched depth. */
  assert.match(fn, /invoke\("get_undo_state", \{ sessionId \}\)/);
  assert.match(fn, /refused whole, nothing was/);
  /* Multi runs invoke one at a time, force always false. */
  assert.match(fn, /invoke\(command, \{ sessionId, force: false \}\)/);
  assert.doesNotMatch(fn, /force: true/);
  /* Stops on session switch / turn start / divergence. */
  assert.match(fn, /the session changed/);
  assert.match(fn, /a turn started/);
  assert.match(fn, /changed since the edit/);
  assert.match(fn, /were not attempted/);
  /* Bare and count-1 keep the old single path (force dialog). */
  assert.match(fn, /if \(parsed\.count === 1\) \{ doUndoRedo\(redo, false\); return; \}/);
  assert.match(fn, /if \(want === 1\) \{ doUndoRedo\(redo, false\); return; \}/);
  /* Reentrancy guard shared with the buttons. */
  assert.match(fn, /state\.undoBusy = true/);
  assert.match(app, /state\.undoBusy;/);
});

test("slash case, palette entries, info and Settings docs", () => {
  assert.match(app, /case "undo": case "redo": \{/);
  assert.match(app, /runUndoSlash\(name === "redo", rest\)/);
  assert.match(app, /"Undo several edits\\u2026", "\/undo <count>"/);
  assert.match(app, /"Redo several edits\\u2026", "\/redo <count>"/);
  assert.match(app, /"Undo stack status", "\/undo status"/);
  assert.match(app,
    /undo: "Undo agent file edits \\u2014 count, all or status follows \(status works mid-turn; undoing waits\)"/);
  assert.match(html, /<kbd>\/undo \[count\|all\|status\]<\/kbd>/);
  assert.match(html, /refuses <strong>whole<\/strong>/);
  assert.match(html, /<strong>never forces<\/strong>/);
  assert.doesNotMatch(html,
    /Built-ins that take no argument \(<kbd>\/undo<\/kbd>/);
});

test("round-104 guard gone; DEMO stacks and scene staged", () => {
  assert.doesNotMatch(app, /const NO_ARG_SLASH/);
  /* DEMO mock keeps real stacks so multi moves several. */
  assert.match(app, /undoStack: \["src\/main\.rs"\], redoStack: \[\]/);
  assert.match(app, /function demoSyncUndo\(\)/);
  assert.match(app, /scene === "undo-slash"/);
  assert.match(app, /runUndoSlash\(false, "2"\)/);
  assert.match(app, /scene === "slash-strict"/);
  assert.match(shots, /"help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
