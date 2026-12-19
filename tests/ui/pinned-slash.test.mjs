/* Round 140 pinned by typing: pinned sessions sat at the
 * top of the sidebar with no typed way to list them or jump
 * to one — /pin and /unpin organise the current session
 * only, and typing /pinned went to the model as a billed
 * prompt. Now /pinned [status|list|open <n>] lists them in
 * sidebar order (top is 1) and open <n> switches through
 * resumeSession. Listing only — nothing fetched, pinned,
 * unpinned or deleted, no unpin-all verb. Parser and status
 * text exercised for real; wiring is static contract; the
 * DEMO scene exercises the real handlers in check-ui.mjs.
 * UI-only: no core/CLI/shell change (shell still uncompiled
 * on this VM — missing webkit2gtk/gtk).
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

const helperSrc = app.slice(app.indexOf("function parsePinnedSlash"),
  app.indexOf("function pinnedEntries"));
const make = new Function(helperSrc +
  "\nreturn { parsePinnedSlash, pinnedStatusText };");
const n = make();

test("bare, status and list report the pinned sessions", () => {
  for (const arg of ["", "   ", null, "status", "STATUS",
                     " list ", "show", "report", "count"]) {
    assert.deepEqual(n.parsePinnedSlash(arg),
      { action: "status" }, String(arg));
  }
});

test("open <n> and a bare number switch by sidebar order", () => {
  assert.deepEqual(n.parsePinnedSlash("open 1"),
    { action: "open", index: 0 });
  assert.deepEqual(n.parsePinnedSlash("go 3"),
    { action: "open", index: 2 });
  assert.deepEqual(n.parsePinnedSlash("2"),
    { action: "open", index: 1 });
  assert.deepEqual(n.parsePinnedSlash("OPEN 12"),
    { action: "open", index: 11 });
});

test("unknown, extra and bad numbers refuse, unrepeated", () => {
  for (const arg of ["frobnicate-secret", "status please",
                     "clear", "unpin-all", "open", "open 0",
                     "open -1", "open two", "open 1 2", "0",
                     "--yes"]) {
    const err = n.parsePinnedSlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /Usage: \/pinned/);
    assert.match(err, /Nothing was changed/);
    assert.ok(!err.includes("secret"), "word must not be echoed");
  }
});

test("status lists in order, marking the open session", () => {
  const text = n.pinnedStatusText([
    { title: "Add MCP one-click connect" },
    { title: "parser experiment", current: true },
  ], { demo: true });
  assert.match(text, /Pinned sessions \(2, sidebar order, top is 1\)/);
  assert.match(text, /1\. “Add MCP one-click connect”/);
  assert.match(text, /2\. “parser experiment” \(open now\)/);
  assert.match(text, /\/pinned open <n> switches to one/);
  assert.match(text, /DEMO: mock sessions, nothing persists/);
});

test("status flags archived/worktree and caps the naming", () => {
  const many = Array.from({ length: 12 }, (_, i) => ({
    title: "Session " + (i + 1),
    archived: i === 0,
    worktree: i === 1 ? "boc/docs-pass" : null,
  }));
  const text = n.pinnedStatusText(many, {});
  assert.match(text, /Pinned sessions \(12,/);
  assert.match(text, /\(archived\)/);
  assert.match(text, /worktree boc\/docs-pass/);
  assert.match(text, /and 2 more in the sidebar/);
  assert.ok(!text.includes("Session 11"), "past ten is counted");
  assert.ok(!text.includes("DEMO"));
});

test("status states listing-only, no-unpin-all scope", () => {
  const text = n.pinnedStatusText([{ title: "A" }], {});
  assert.match(text, /Listing only/);
  assert.match(text,
    /nothing is fetched, pinned, unpinned or deleted/);
  assert.match(text, /\/pin and \/unpin organise this session/);
  assert.match(text, /switching sends no prompt/);
});

test("empty status explains how to pin one", () => {
  const text = n.pinnedStatusText([], {});
  assert.match(text, /No pinned sessions/);
  assert.match(text, /\/pin keeps this session at the top/);
  assert.match(text, /pinning unarchives it/);
  assert.match(text, /Listing only/);
});

test("mid-turn path, shared switch, palette, Settings, DEMO", () => {
  /* queueSubmit runs status immediately, refuses open with
   * text kept, before the typo guard; a custom Markdown
   * /pinned still wins. */
  const queue = app.slice(app.indexOf("function queueSubmit"),
    app.indexOf("function holdQueue"));
  assert.ok(queue.includes("\\/(pinned)"));
  assert.match(queue, /cmd\.name\.toLowerCase\(\) === "pinned"/);
  assert.ok(queue.indexOf('"(pinned)"') <
    queue.indexOf("refuseSlashTypo(text)"));
  assert.match(queue, /\/pinned open switches sessions/);
  assert.match(app, /"jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /pinned: "Pinned sessions/);
  assert.match(app, /case "pinned": \{/);
  /* Switching goes through the shared resumeSession. */
  assert.match(app, /await resumeSession\(entry\.session\)/);
  assert.match(app,
    /"Pinned sessions status", "\/pinned"/);
  assert.match(app, /"Open pinned session/);
  assert.match(html,
    /<kbd>\/pinned \[status\|list\|open &lt;n&gt;\]<\/kbd>/);
  assert.match(html, /Listing only<\/strong> — nothing is fetched/);
  assert.match(html, /\/jump \/archived \/pinned\)/);
  assert.match(app, /scene === "pinned-slash"/);
  assert.match(shots, /"archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
