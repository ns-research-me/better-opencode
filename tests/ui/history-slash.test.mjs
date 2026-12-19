/* Round 128 history by typing: the ↑ prompt history (round
 * 88) records every submit verbatim, a pasted secret
 * included, and the only way to get an entry out was
 * restarting the app; typing /history went to the model as
 * a prompt. Now /history [status|clear|remove <n>] reports
 * newest-first by number/kind/size without repeating entry
 * text, drops one or all, acts immediately mid-turn, and a
 * valid /history is itself never recorded. Parser and
 * status report exercised for real; wiring is static
 * contract; the DEMO scene exercises the real handlers in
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

const helperSrc = app.slice(app.indexOf("const MAX_PROMPT_HISTORY"),
  app.indexOf("/* The one clear, shared by the palette"));
const make = new Function(
  "const state = { customCommands: [] };\n" + helperSrc +
  "\nreturn { parseHistorySlash, isValidHistorySlash," +
  " historyEntryKind, historyStatusText, MAX_PROMPT_HISTORY," +
  " state };");
const h = make();

const ENTRIES = [
  "Why does the parser reject a trailing comma?",
  "!git status",
  "/variant high",
  "Use this demo token value sk-demo-not-real-1234\n" +
    "and keep it out of the transcript",
];

test("bare/status and clear verbs, with aliases", () => {
  for (const arg of ["", "   ", null, "status", "STATUS",
                     "show", "list"]) {
    assert.deepEqual(h.parseHistorySlash(arg),
      { action: "status" }, String(arg));
  }
  assert.deepEqual(h.parseHistorySlash("clear"),
    { action: "clear" });
  assert.deepEqual(h.parseHistorySlash("empty"),
    { action: "clear" });
});

test("remove/drop take one newest-first number, 1-based", () => {
  assert.deepEqual(h.parseHistorySlash("remove 1"),
    { action: "remove", index: 0 });
  assert.deepEqual(h.parseHistorySlash("drop 4"),
    { action: "remove", index: 3 });
});

test("extra words refuse, changing/clearing nothing", () => {
  for (const [arg, phrase] of [["status now", "Nothing was changed"],
                               ["clear now", "Nothing was cleared"]]) {
    const err = h.parseHistorySlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /Usage: \/history/);
    assert.ok(err.includes(phrase), arg + ": " + err);
  }
});

test("remove refuses missing, word and signed numbers", () => {
  for (const arg of ["remove", "drop", "remove two", "remove -1",
                     "remove 1 2", "remove 1.5", "remove --force"]) {
    const err = h.parseHistorySlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /Usage: \/history remove <n>/);
    assert.match(err, /newest is 1/);
    assert.ok(!err.includes("--force"), "flag must not be echoed");
  }
});

test("unknown verb refuses with usage, unrepeated", () => {
  for (const arg of ["frobnicate-secret", "delete 1",
                     "sk-demo-not-real-1234"]) {
    const err = h.parseHistorySlash(arg).error;
    assert.match(err, /does not know that verb/);
    assert.match(err, /Usage: \/history/);
    assert.ok(!err.includes(arg), "argument must not be echoed");
    assert.ok(!err.includes("secret"), "verb must not be echoed");
  }
});

test("a valid /history is not recorded; a typo or custom is", () => {
  assert.equal(h.isValidHistorySlash("/history"), true);
  assert.equal(h.isValidHistorySlash("/history clear"), true);
  assert.equal(h.isValidHistorySlash(" /history remove 2 "), true);
  assert.equal(h.isValidHistorySlash("/history bogus"), false);
  assert.equal(h.isValidHistorySlash("/historyx clear"), false);
  assert.equal(h.isValidHistorySlash("a prompt"), false);
  /* A custom Markdown /history wins and records as ordinary. */
  h.state.customCommands = [{ name: "history" }];
  assert.equal(h.isValidHistorySlash("/history clear"), false);
  h.state.customCommands = [];
});

test("status is newest-first kind/size, never entry text", () => {
  assert.equal(h.MAX_PROMPT_HISTORY, 50);
  assert.equal(h.historyEntryKind("!git status"), "!shell command");
  assert.equal(h.historyEntryKind("!!literal"), "prompt");
  assert.equal(h.historyEntryKind("/variant high"), "slash command");
  assert.equal(h.historyEntryKind("//literal"), "prompt");
  const text = h.historyStatusText(ENTRIES, { demo: true });
  assert.match(text, /Prompt history \(4 of 50, newest first\)/);
  assert.match(text, /1\. prompt, \d+ characters, 2 lines/);
  assert.match(text, /2\. slash command, 13 characters/);
  assert.match(text, /3\. !shell command, 11 characters/);
  assert.match(text, /4\. prompt, 44 characters/);
  assert.match(text, /not repeated here/);
  assert.match(text, /in-memory only, never stored/i);
  assert.match(text, /itself is not recorded/);
  assert.match(text, /stored sessions, queued prompts and drafts/);
  assert.match(text, /DEMO: mock history, nothing was sent/);
  for (const entry of ENTRIES) {
    assert.ok(!text.includes(entry), "entry text must not repeat");
  }
  assert.ok(!text.includes("sk-demo"), "secret must not repeat");
  /* Older entries beyond the newest ten are counted, not listed. */
  const many = Array.from({ length: 13 }, (_, i) => "prompt " + i);
  const manyText = h.historyStatusText(many, {});
  assert.match(manyText, /Prompt history \(13 of 50/);
  assert.match(manyText, /plus 3 older/);
  assert.ok(!manyText.includes("11. prompt"));
  const empty = h.historyStatusText([], { demo: false });
  assert.match(empty, /Prompt history is empty/);
  assert.match(empty, /cap 50, in-memory only, never stored/);
});

test("built-ins, shared handlers, palette, Settings, DEMO", () => {
  assert.match(app, /"worktree", "worktrees", "queue", "attach", "history", "notify", "tray",\s*"update", "updates", "setup", "wizard", "onboarding", "voice", "status", "mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /history: "Prompt history/);
  assert.match(app, /case "history": \{/);
  /* Mid-turn: queueSubmit runs it before the permission refusal. */
  const queue = app.slice(app.indexOf("function queueSubmit"),
    app.indexOf("function holdQueue"));
  assert.ok(queue.indexOf("historyMatch") <
    queue.indexOf("state.pendingPermission"));
  assert.match(queue, /runHistorySlash\(historyMatch\[2\]/);
  /* Composer submit skips recording a valid /history only. */
  assert.match(app,
    /if \(!isValidHistorySlash\(text\)\) recordPromptHistory\(text\);/);
  assert.match(app, /function clearPromptHistory\(\)/);
  assert.match(app, /function removePromptHistoryAt\(index\)/);
  assert.match(app, /add\("action", "Prompt history status"/);
  assert.match(app, /" entries \\u00b7 \/history clear"/);
  assert.match(html,
    /<kbd>\/history \[status\|clear\|remove\]<\/kbd>/);
  assert.match(html, /itself is <strong>not recorded<\/strong>/);
  assert.match(html, /\/worktree \/worktrees \/queue \/attach \/history \/notify \/tray \/update \/updates \/setup \/wizard \/onboarding \/voice \/status \/mode \/context \/drafts \/jump \/archived \/pinned\)/);
  assert.match(app, /scene === "history-slash"/);
  assert.match(app, /queueSubmit\("\/history clear"\)/);
  assert.match(shots, /"queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
