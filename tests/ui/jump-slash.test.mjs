/* Round 138 jump by typing: moving around a long transcript
 * was the Latest pill, Alt+Up/Down and palette entries only,
 * so typing /jump went to the model as a billed prompt, and
 * landing on a named prompt or the very top meant scrollbar
 * hunting. Now /jump [latest|top|first|last|prev|next|
 * prompt <n>|<n>|status] scrolls this transcript from the
 * composer. Display only — nothing sent, fetched or stored.
 * Parser and status text exercised for real; wiring is
 * static contract; the DEMO scene exercises the real
 * handlers in check-ui.mjs. UI-only: no core/CLI/shell
 * change (shell still uncompiled on this VM — missing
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

const helperSrc = app.slice(app.indexOf("function parseJumpSlash"),
  app.indexOf("function runJumpSlash"));
const make = new Function(helperSrc +
  "\nreturn { parseJumpSlash, jumpStatusText };");
const n = make();

test("bare, latest and bottom go to the latest message", () => {
  for (const arg of ["", "   ", null, "latest", "LATEST",
                     " bottom "]) {
    assert.deepEqual(n.parseJumpSlash(arg),
      { action: "latest" }, String(arg));
  }
});

test("top, first, last, prev, next and status are explicit", () => {
  assert.deepEqual(n.parseJumpSlash("top"), { action: "top" });
  assert.deepEqual(n.parseJumpSlash("first"),
    { action: "first" });
  assert.deepEqual(n.parseJumpSlash("last"), { action: "last" });
  for (const arg of ["prev", "previous", "earlier"]) {
    assert.deepEqual(n.parseJumpSlash(arg),
      { action: "prev" }, arg);
  }
  for (const arg of ["next", "later"]) {
    assert.deepEqual(n.parseJumpSlash(arg),
      { action: "next" }, arg);
  }
  for (const arg of ["status", "show", "report"]) {
    assert.deepEqual(n.parseJumpSlash(arg),
      { action: "status" }, arg);
  }
});

test("prompt <n> and a bare number land on that prompt", () => {
  assert.deepEqual(n.parseJumpSlash("prompt 1"),
    { action: "prompt", index: 0 });
  assert.deepEqual(n.parseJumpSlash("prompt 12"),
    { action: "prompt", index: 11 });
  assert.deepEqual(n.parseJumpSlash("3"),
    { action: "prompt", index: 2 });
});

test("unknown, extra and bad numbers refuse, unrepeated", () => {
  for (const arg of ["frobnicate-secret", "latest please",
                     "top now", "prompt", "prompt 0", "0",
                     "prompt -1", "prompt two", "prompt 1 2",
                     "session 2", "end"]) {
    const err = n.parseJumpSlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /Usage: \/jump/);
    assert.match(err, /Nothing was scrolled/);
    assert.ok(!err.includes("secret"), "word must not be echoed");
  }
});

test("status counts prompts, outline and view position", () => {
  const text = n.jumpStatusText(
    { prompts: 6, current: 2, atBottom: false, unseen: true },
    { demo: true });
  assert.match(text, /6 prompts in this session/);
  assert.match(text, /prompt 2 is outlined/);
  assert.match(text, /scrolled up with new activity below/);
  assert.match(text, /DEMO: mock transcript, nothing ran/);
  const bottom = n.jumpStatusText(
    { prompts: 1, current: 0, atBottom: true, unseen: false },
    {});
  assert.match(bottom, /1 prompt in this session/);
  assert.match(bottom, /view is at the latest message/);
  assert.ok(!bottom.includes("outlined"));
  assert.ok(!bottom.includes("DEMO"));
});

test("status states display-only scope and compaction count", () => {
  const text = n.jumpStatusText(
    { prompts: 3, current: 0, atBottom: false, unseen: false },
    {});
  assert.match(text, /Jumping only scrolls/);
  assert.match(text, /nothing is sent, fetched or stored/);
  assert.match(text, /replaced by compaction is not counted/);
  assert.match(text, /\/jump prompt <n> lands on one prompt/);
});

test("empty status explains there is nothing to count", () => {
  const text = n.jumpStatusText({ prompts: 0 }, {});
  assert.match(text, /No prompts in this session yet/);
  assert.match(text, /\/jump latest still goes to the bottom/);
  assert.match(text, /Jumping only scrolls/);
});

test("mid-turn path, built-ins, palette, Settings, DEMO", () => {
  /* queueSubmit runs every verb immediately, before the
   * typo guard, and a custom Markdown /jump still wins. */
  const queue = app.slice(app.indexOf("function queueSubmit"),
    app.indexOf("function holdQueue"));
  assert.ok(queue.includes("\\/(jump)"));
  assert.match(queue, /cmd\.name\.toLowerCase\(\) === "jump"/);
  assert.ok(queue.indexOf('"(jump)"') <
    queue.indexOf("refuseSlashTypo(text)"));
  assert.match(app, /"mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /jump: "Jump in this transcript/);
  assert.match(app, /case "jump": \{/);
  assert.match(app, /"Jump to latest message", "\\u2193 \\u00b7 \/jump"/);
  assert.match(app, /"Jump to top of transcript", "\/jump top"/);
  assert.match(app, /"Jump to prompt\\u2026", "\/jump prompt <n>"/);
  assert.match(html,
    /<kbd>\/jump \[latest\|top\|first\|last\|prev\|next\|prompt &lt;n&gt;\|&lt;n&gt;\|status\]<\/kbd>/);
  assert.match(html, /Display only<\/strong> — it scrolls/);
  assert.match(html, /\/mode \/context \/drafts \/jump \/archived \/pinned\)/);
  assert.match(app, /scene === "jump-slash"/);
  assert.match(shots, /"drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
