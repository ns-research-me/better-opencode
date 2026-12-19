/* Round 126 queue by typing: managing queued prompts was
 * the panel's Edit/×/Clear/Send next now buttons and two
 * palette entries only, so typing /queue went to the model
 * as a prompt, and mid-turn there was no typed way to clear
 * a queue no longer wanted. Now /queue [status|clear|
 * send-next|remove <n>|edit <n>] drives the same shared
 * handlers; status/clear/remove/edit act immediately
 * mid-turn like /stop, send-next waits. Parser and status
 * report exercised for real; wiring is static contract;
 * the DEMO scene exercises the real handlers in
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

const helperSrc = app.slice(app.indexOf("function parseQueueSlash"),
  app.indexOf("/* The one clear"));
const make = new Function("const MAX_QUEUED_PROMPTS = 10;\n" +
  helperSrc + "\nreturn { parseQueueSlash, queueStatusText };");
const h = make();

const QUEUE = [
  { text: "secret first prompt", sessionId: "s1", mode: "build" },
  { text: "second prompt", sessionId: "s1", mode: "plan" },
  { text: "third prompt", sessionId: "s2", mode: "build" },
];

test("bare/status/show/list reports, changing nothing", () => {
  for (const arg of ["", "   ", null, "status", "STATUS", "show",
                     "list"]) {
    assert.deepEqual(h.parseQueueSlash(arg), { action: "status" },
      String(arg));
  }
});

test("clear and send-next verbs, with aliases", () => {
  assert.deepEqual(h.parseQueueSlash("clear"), { action: "clear" });
  assert.deepEqual(h.parseQueueSlash("empty"), { action: "clear" });
  for (const arg of ["send-next", "next", "send", "resume",
                     "SEND-NEXT"]) {
    assert.deepEqual(h.parseQueueSlash(arg),
      { action: "send-next" }, arg);
  }
});

test("remove/edit take one panel number, 1-based", () => {
  assert.deepEqual(h.parseQueueSlash("remove 2"),
    { action: "remove", index: 1 });
  assert.deepEqual(h.parseQueueSlash("edit 1"),
    { action: "edit", index: 0 });
  assert.deepEqual(h.parseQueueSlash("remove 10"),
    { action: "remove", index: 9 });
});

test("extra words refuse, changing/sending/clearing nothing", () => {
  for (const [arg, phrase] of [["status now", "Nothing was changed"],
                               ["clear now", "Nothing was cleared"],
                               ["send-next please", "Nothing was sent"]]) {
    const err = h.parseQueueSlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /Usage: \/queue/);
    assert.ok(err.includes(phrase), arg + ": " + err);
  }
});

test("remove/edit refuse missing, word and signed numbers", () => {
  for (const arg of ["remove", "edit", "remove two", "edit -1",
                     "remove 1 2", "edit 1.5", "remove --force"]) {
    const err = h.parseQueueSlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /Usage: \/queue (remove|edit) <n>/);
    assert.match(err, /Nothing was changed/);
    assert.ok(!err.includes("--force"), "flag must not be echoed");
  }
});

test("unknown verb refuses with usage, unrepeated", () => {
  for (const arg of ["frobnicate-secret", "prune", "delete 1",
                     "~/secret/path"]) {
    const err = h.parseQueueSlash(arg).error;
    assert.match(err, /does not know that verb/);
    assert.match(err, /Usage: \/queue/);
    assert.ok(!err.includes(arg), "argument must not be echoed");
  }
});

test("status names number/session/mode, never prompt text", () => {
  const text = h.queueStatusText(QUEUE, { held: true,
    sending: false, activeSessionId: "s1", demo: true });
  assert.match(text, /Queued prompts \(3, held/);
  assert.match(text, /1\. this session, build mode/);
  assert.match(text, /2\. this session, plan mode/);
  assert.match(text, /3\. another session, build mode/);
  assert.match(text, /\/queue send-next/);
  assert.match(text, /Prompt text is not repeated/);
  assert.match(text, /DEMO: mock queue, nothing will send/);
  assert.ok(!text.includes("secret first prompt"));
  assert.ok(!text.includes("second prompt"));
  const sending = h.queueStatusText(QUEUE, { held: false,
    sending: true, activeSessionId: "s1", demo: false });
  assert.match(sending, /sending one by one/);
  const empty = h.queueStatusText([], { demo: false });
  assert.match(empty, /Queue is empty/);
  assert.match(empty, /cap 10, in-memory only, never stored/);
});

test("built-ins, mid-turn exception, shared handlers, palette, Settings, DEMO", () => {
  assert.match(app, /"worktree", "worktrees", "queue", "attach", "history", "notify", "tray",\s*"update", "updates", "setup", "wizard", "onboarding", "voice", "status", "mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /queue: "Queued prompts/);
  assert.match(app, /case "queue": \{/);
  /* Mid-turn: management acts now, send-next refuses with
   * the text kept; a custom Markdown /queue still wins. */
  assert.match(app, /const queueMatch =/);
  assert.match(app, /cmd\.name\.toLowerCase\(\) === "queue"/);
  assert.match(app, /\/queue send-next waits for this turn/);
  assert.match(app, /runQueueSlash\(queueMatch\[2\] \|\| ""\);/);
  /* One shared handler per act: panel, palette and slash. */
  assert.match(app, /function clearQueuedPrompts\(\)/);
  assert.match(app, /function resumeQueuedPrompts\(\)/);
  assert.match(app, /function removeQueuedPromptAt\(i\)/);
  assert.match(app,
    /\$\("queue-clear"\)\.addEventListener\("click", \(\) => clearQueuedPrompts\(\)\);/);
  assert.match(app,
    /\$\("queue-resume"\)\.addEventListener\("click", \(\) => resumeQueuedPrompts\(\)\);/);
  assert.match(app, /remove\.addEventListener\("click", \(\) => removeQueuedPromptAt\(i\)\);/);
  /* Resume guards: another session's head never lands here. */
  assert.match(app, /queued for another " \+\n {6}"session/);
  assert.match(app, /add\("action", "Queued prompts status",/);
  assert.match(app, /" queued \\u00b7 \/queue send-next"/);
  assert.match(app, /" queued \\u00b7 \/queue clear"/);
  assert.match(html,
    /<kbd>\/queue \[status\|clear\|send-next\|remove\|edit\]<\/kbd>/);
  assert.match(html, /without repeating their text/);
  assert.match(html, /\/worktree \/worktrees \/queue \/attach \/history \/notify \/tray \/update \/updates \/setup \/wizard \/onboarding \/voice \/status \/mode \/context \/drafts \/jump \/archived \/pinned\)/);
  assert.match(app, /scene === "queue-slash"/);
  assert.match(app, /queueSubmit\(input\.value\);/);
  assert.match(shots, /"worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
