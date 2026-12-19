/* Round 137 drafts by typing: per-session composer drafts
 * (round 96) were a sidebar badge only — no way to list which
 * sessions hold an unsent draft, drop one, or jump to it —
 * and typing /drafts went to the model as a billed prompt.
 * Now /drafts [status|clear|remove <n>|open <n>] lists the
 * drafts stashed for other sessions (text never repeated),
 * open switches through resumeSession, remove/clear drop.
 * In-memory only; a dropped draft cannot be recovered.
 * Parser and report text exercised for real; wiring is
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

const helperSrc = app.slice(app.indexOf("function parseDraftsSlash"),
  app.indexOf("/* Round 137: the stashed drafts"));
const make = new Function(helperSrc +
  "\nreturn { parseDraftsSlash, draftsStatusText };");
const n = make();

const entries = [
  { id: "b", title: "Add MCP one-click connect", chars: 42,
    lines: 1, images: 1, archived: false },
  { id: "a", title: "Old parser notes", chars: 1, lines: 3,
    images: 2, archived: true },
];

test("bare, status, show, list and report list the drafts", () => {
  for (const arg of ["", "   ", null, "status", "STATUS",
                     "show", "list", "report"]) {
    assert.deepEqual(n.parseDraftsSlash(arg),
      { action: "status" }, String(arg));
  }
});

test("clear, remove and open are explicit verbs with numbers", () => {
  assert.deepEqual(n.parseDraftsSlash("clear"),
    { action: "clear" });
  assert.deepEqual(n.parseDraftsSlash(" EMPTY "),
    { action: "clear" });
  assert.deepEqual(n.parseDraftsSlash("remove 2"),
    { action: "remove", index: 1 });
  assert.deepEqual(n.parseDraftsSlash("drop 1"),
    { action: "remove", index: 0 });
  assert.deepEqual(n.parseDraftsSlash("open 1"),
    { action: "open", index: 0 });
  assert.deepEqual(n.parseDraftsSlash("go 3"),
    { action: "open", index: 2 });
});

test("unknown, extra and bad numbers refuse, unrepeated", () => {
  for (const arg of ["frobnicate-secret", "clear all",
                     "status now", "open", "open 0",
                     "remove -1", "open 1 please",
                     "delete 1"]) {
    const err = n.parseDraftsSlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /Usage: \/drafts/);
    assert.match(err, /Nothing was/);
    assert.ok(!err.includes("secret"), "word must not be echoed");
  }
});

test("report numbers drafts with title, size and images", () => {
  const text = n.draftsStatusText(entries, {});
  assert.match(text,
    /Composer drafts in other sessions \(2, most recently stashed first\)/);
  assert.match(text,
    /1\. “Add MCP one-click connect” — 42 chars, 1 staged image;/);
  assert.match(text,
    /2\. “Old parser notes” \(archived\) — 1 char, 3 lines, 2 staged images\./);
  assert.ok(!text.includes("DEMO"));
});

test("report states in-memory scope and no recovery", () => {
  const text = n.draftsStatusText(entries, { demo: true });
  assert.match(text, /Draft text is not repeated here/);
  assert.match(text, /\/drafts open <n> switches to that session/);
  assert.match(text, /unsent; switching sends no prompt/);
  assert.match(text, /dropped draft cannot be recovered/);
  assert.match(text, /in-memory only — never stored, gone on restart/);
  assert.match(text, /at most 20 kept \(oldest evicted first\)/);
  assert.match(text, /current composer is not counted/);
  assert.match(text, /DEMO: mock sessions, nothing persists/);
});

test("empty report explains where drafts live", () => {
  const text = n.draftsStatusText([], {});
  assert.match(text, /No composer drafts in other sessions/);
  assert.match(text, /sidebar shows a draft badge/);
  assert.match(text, /cannot be sent into the wrong session/);
  assert.match(text, /in-memory only/);
});

test("unlisted and session-less drafts are named honestly", () => {
  const text = n.draftsStatusText([
    { id: "gone", title: null, chars: 5, lines: 1, images: 0 },
    { id: "", title: null, chars: 0, lines: 0, images: 1 },
    { id: "x", title: "t".repeat(80), chars: 2, lines: 1,
      images: 0 },
  ], {});
  assert.match(text, /“a session no longer listed” — 5 chars/);
  assert.match(text, /“no session yet” — 0 chars, 1 staged image/);
  assert.match(text, new RegExp("“" + "t".repeat(59) + "…”"));
  assert.ok(!text.includes("t".repeat(60)), "title capped");
});

test("mid-turn path, built-ins, palette, Settings, DEMO", () => {
  /* queueSubmit runs status/clear/remove immediately,
   * refuses open with text kept, before the typo guard,
   * and a custom Markdown /drafts still wins. */
  const queue = app.slice(app.indexOf("function queueSubmit"),
    app.indexOf("function holdQueue"));
  assert.ok(queue.includes("\\/(drafts)"));
  assert.match(queue, /cmd\.name\.toLowerCase\(\) === "drafts"/);
  assert.match(queue, /parsed\.action === "open"/);
  assert.ok(queue.indexOf('"(drafts)"') <
    queue.indexOf("refuseSlashTypo(text)"));
  assert.match(app, /"mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /drafts: "Composer drafts in other sessions/);
  assert.match(app, /case "drafts": \{/);
  assert.match(app, /"Composer drafts status", "\/drafts"/);
  assert.match(app, /"Clear composer drafts \(other sessions\)"/);
  assert.match(html,
    /<kbd>\/drafts \[status\|clear\|remove &lt;n&gt;\|open &lt;n&gt;\]<\/kbd>/);
  assert.match(html, /in-memory only<\/strong> — never stored/);
  assert.match(html, /\/mode \/context \/drafts \/jump \/archived \/pinned\)/);
  assert.match(app, /scene === "drafts-slash"/);
  assert.match(shots, /"context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
