/* Round 144 compact with a chosen tail: the kept tail was
 * fixed at the 6 most recent messages in the app and preview
 * always went on to the confirm, so a chosen tail (or a
 * counts-only look) meant `boc sessions compact-history
 * --keep <n>` in a terminal. Now /compact [preview]
 * [keep <n>|<n>] mirrors the CLI's --keep and preview only
 * reports; bare is unchanged. Parser and preview text
 * exercised for real; wiring is static contract; the DEMO
 * scene exercises the real handlers in check-ui.mjs. The
 * shell gained an optional keep_recent argument and remains
 * uncompiled on this VM (missing webkit2gtk/gtk).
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
const shell = read("src-tauri/src/main.rs");
const shots = read("scripts/screenshots.mjs");

const helperSrc = app.slice(app.indexOf("const COMPACT_DEFAULT_KEEP"),
  app.indexOf("async function compactSessionHistory"));
const make = new Function(helperSrc +
  "\nreturn { parseCompactSlash, compactPreviewText };");
const n = make();

test("bare keeps 6 and asks; preview only reports", () => {
  assert.deepEqual(n.parseCompactSlash(""),
    { previewOnly: false, keepRecent: 6, keepExplicit: false });
  assert.deepEqual(n.parseCompactSlash("preview"),
    { previewOnly: true, keepRecent: 6, keepExplicit: false });
  assert.deepEqual(n.parseCompactSlash("STATUS"),
    { previewOnly: true, keepRecent: 6, keepExplicit: false });
  assert.deepEqual(n.parseCompactSlash("dry-run"),
    { previewOnly: true, keepRecent: 6, keepExplicit: false });
});

test("keep forms name the verbatim tail, 0 included", () => {
  for (const [arg, keep] of [["keep 2", 2], ["keep 0", 0],
      ["--keep 12", 12], ["keep=3", 3], ["--keep=1000", 1000],
      ["4", 4], ["preview keep 2", 2], ["keep 2 preview", 2]]) {
    const parsed = n.parseCompactSlash(arg);
    assert.equal(parsed.keepRecent, keep, arg);
    assert.equal(parsed.keepExplicit, true, arg);
  }
  assert.equal(n.parseCompactSlash("preview keep 2").previewOnly,
    true);
});

test("unknown, duplicate and over-cap refuse, unrepeated", () => {
  for (const arg of ["frobnicate-secret", "keep", "keep two",
      "keep -1", "keep 2 keep 3", "preview preview", "2 3",
      "keep 2 please", "--yes", "keep 1001", "1001"]) {
    const err = n.parseCompactSlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /Nothing was compacted/);
    assert.ok(!err.includes("secret"), "words must not be echoed");
    assert.ok(!err.includes("frobnicate"),
      "words must not be echoed");
  }
  assert.match(n.parseCompactSlash("keep 1001").error,
    /at most 1000/);
});

test("preview text: counts, honest scope, nothing changed", () => {
  const text = n.compactPreviewText({ would_compact: true,
    removed_count: 20, kept_recent: 2, keep_recent: 2,
    messages_before: 22, candidate_messages: 3,
    tokens_before: 900, candidate_tokens_after: 200 }, false);
  assert.match(text, /^Preview: 20 older message\(s\)/);
  assert.match(text, /offline extractive summary/);
  assert.match(text, /no model contacted, nothing billed/);
  assert.match(text, /2 most recent would stay verbatim/);
  assert.match(text, /Nothing was changed/);
  assert.match(text, /\/compact keep 2 asks before applying/);
  assert.ok(!text.includes("DEMO"));
  const demo = n.compactPreviewText({ would_compact: false,
    skip_reason: "nothing_to_summarize", messages_before: 4,
    keep_recent: 6, candidate_tokens_after: 0,
    tokens_before: 0 }, true);
  assert.match(demo, /^DEMO preview \(simulated\):/);
  assert.match(demo, /nothing to compact yet/);
  assert.match(demo, /Nothing was changed/);
});

test("run guards: older-shell mismatch, preview, confirm", () => {
  const fn = app.slice(app.indexOf(
    "async function compactSessionHistory(options)"),
    app.indexOf("async function runCompactSlash"));
  /* Bare keeps the round-92 invocation; a named keep is sent
   * and a backend answering a different keep_recent (older
   * shell ignoring the argument) refuses before confirm. */
  assert.match(fn, /opts\.keepExplicit\s*\?\s*\{ sessionId, dryRun, keepRecent \}/);
  assert.match(fn, /preview\.keep_recent !== keepRecent/);
  assert.match(fn, /does not take a chosen \/compact/);
  assert.ok(fn.indexOf("preview.keep_recent !== keepRecent") <
    fn.indexOf("confirmDialog"));
  /* Preview returns before the confirm; apply only after it. */
  assert.ok(fn.indexOf("opts.previewOnly") <
    fn.indexOf("confirmDialog"));
  assert.ok(fn.indexOf("confirmDialog") <
    fn.indexOf("invokeArgs(false)"));
  /* The tail growing past the ask is named in the confirm. */
  assert.match(fn, /orphan tool result/);
  assert.match(fn, /state\.turnInFlight \|\| state\.sending/);
});

test("shell: optional keep_recent, capped, same core call", () => {
  assert.match(shell, /keep_recent: Option<usize>/);
  assert.match(shell,
    /keep_recent\.unwrap_or\(MANUAL_KEEP_RECENT\)/);
  assert.match(shell, /keep_recent > 1000/);
  assert.match(shell,
    /compact_messages_manual\(messages, keep_recent\)/);
  assert.match(shell, /compact_session_history,\n/);
});

test("DEMO mirrors the chosen tail, labelled", () => {
  const demo = app.slice(app.indexOf(
    'case "compact_session_history":'),
    app.indexOf('case "stop_turn":'));
  assert.match(demo,
    /args\.keepRecent == null \? 6 : args\.keepRecent/);
  assert.match(demo, /keep_recent: keepRecent/);
  assert.match(demo, /rest\.length - keepRecent/);
  assert.match(demo, /simulated: true/);
});

test("slash, palette, autocomplete, Settings, DEMO wiring", () => {
  assert.match(app, /case "compact": \{/);
  assert.match(app, /runCompactSlash\(rest\)/);
  assert.match(app,
    /compact: "Summarize older history \\u2014 preview\/status\/report, or keep <n>/);
  assert.match(app, /"Compact session history", "\/compact"/);
  assert.match(app,
    /"Compact preview \(change nothing\)",\s*"\/compact preview"/);
  assert.match(app,
    /"Compact keeping N recent\\u2026",\s*"\/compact keep <n>"/);
  assert.match(html,
    /<kbd>\/compact \[preview\] \[keep &lt;n&gt;\]<\/kbd>/);
  assert.match(html, /bare <kbd>\/compact<\/kbd> keeps 6/);
  assert.match(html, /only reports the exact counts/);
  assert.match(app, /scene === "compact-keep"/);
  assert.match(shots, /"copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
