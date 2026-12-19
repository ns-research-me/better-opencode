/* Round 149 find by typing: /find [text] (round 95) could
 * open and search from the composer, but stepping, closing
 * and asking where you were meant the find bar's buttons/
 * keys, and mid-turn it refused to queue — exactly when
 * reading back through a long turn matters. Now /find
 * [status|next|prev|first|last|close|-- <text>|<text>]:
 * exact single words are verbs, anything else still
 * searches verbatim (a phrase containing a verb included),
 * -- <text> searches a verb word itself, status counts
 * without repeating the query, every verb immediate
 * mid-turn. Parser and status text exercised for real;
 * wiring is static contract; the DEMO scene exercises the
 * real handlers in check-ui.mjs. UI-only, no core/CLI/shell
 * change; the shell remains uncompiled on this VM (missing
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

const helperSrc = app.slice(app.indexOf("function parseFindSlash"),
  app.indexOf("function runFindSlash"));
const make = new Function(helperSrc +
  "\nreturn { parseFindSlash, findStatusText };");
const n = make();

test("bare opens; exact single verbs step/report/close", () => {
  assert.deepEqual(n.parseFindSlash(""),
    { action: "open", query: null });
  for (const arg of ["status", "STATUS", "next", "Next",
      "first", "last"]) {
    assert.deepEqual(n.parseFindSlash(arg),
      { action: arg.toLowerCase() }, arg);
  }
  for (const arg of ["prev", "previous", "PREV"]) {
    assert.deepEqual(n.parseFindSlash(arg),
      { action: "prev" }, arg);
  }
  for (const arg of ["close", "hide", "CLOSE"]) {
    assert.deepEqual(n.parseFindSlash(arg),
      { action: "close" }, arg);
  }
});

test("other text still searches verbatim, -- escapes verbs", () => {
  /* A phrase containing a verb is a search, as before. */
  assert.deepEqual(n.parseFindSlash("next please"),
    { action: "open", query: "next please" });
  assert.deepEqual(n.parseFindSlash("status quo"),
    { action: "open", query: "status quo" });
  assert.deepEqual(n.parseFindSlash("trailing comma"),
    { action: "open", query: "trailing comma" });
  /* A verb word itself, and a --word query, search too. */
  assert.deepEqual(n.parseFindSlash("-- status"),
    { action: "open", query: "status" });
  assert.deepEqual(n.parseFindSlash("-- next"),
    { action: "open", query: "next" });
  assert.deepEqual(n.parseFindSlash("--locked"),
    { action: "open", query: "--locked" });
  const err = n.parseFindSlash("--").error;
  assert.ok(err);
  assert.match(err,
    /Usage: \/find \[status\|next\|prev\|first\|last\|close\|-- <text>\|<text>\]/);
  assert.match(err, /Nothing was searched/);
});

test("status counts the match, query never repeated", () => {
  const shown = n.findStatusText({ open: true,
    hasQuery: true, hits: 6, idx: 1, truncated: false,
    maxHits: 500, thinkingHidden: false, demo: false });
  assert.match(shown, /^Find: match 2 of 6 highlighted\./);
  assert.match(shown, /\/find next and \/find prev step/);
  assert.match(shown, /wrap-around/);
  assert.match(shown, /this session's rendered transcript only/);
  assert.match(shown, /query is not repeated here/);
  assert.match(shown, /nothing is stored/);
  assert.ok(!shown.includes("DEMO"));
  const capped = n.findStatusText({ open: true,
    hasQuery: true, hits: 500, idx: 499, truncated: true,
    maxHits: 500, thinkingHidden: true, demo: true });
  assert.match(capped, /match 500 of 500/);
  assert.match(capped, /capped at the first 500/);
  assert.match(capped, /Reasoning hidden by \/thinking is skipped/);
  assert.match(capped, /DEMO: mock transcript, nothing ran/);
});

test("closed, no-query and no-matches are distinct", () => {
  const closed = n.findStatusText({ open: false,
    hasQuery: false, hits: 0, idx: -1 });
  assert.match(closed, /^Find is closed/);
  assert.match(closed, /no highlights are shown/);
  const noQuery = n.findStatusText({ open: true,
    hasQuery: false, hits: 0, idx: -1 });
  assert.match(noQuery, /open with no query yet/);
  const none = n.findStatusText({ open: true,
    hasQuery: true, hits: 0, idx: -1,
    thinkingHidden: true });
  assert.match(none, /no matches in the rendered transcript/);
  assert.match(none, /replaced by compaction is not rendered/);
  assert.match(none, /Reasoning hidden by \/thinking is skipped/);
  assert.ok(!none.includes("match 1 of"),
    "no matches must not invent a current match");
});

test("stepping wraps and last lands, ghosts re-run first", () => {
  const fn = app.slice(app.indexOf("function landFind"),
    app.indexOf("function openFind"));
  assert.match(fn, /mark\.isConnected/);
  assert.match(fn, /runFind\(query\)/);
  assert.match(fn, /landFind\(target, dir\)/);
  assert.match(fn, /\(find\.idx \+ dir \+ find\.hits\.length\) % find\.hits\.length/);
  const runner = app.slice(app.indexOf("function runFindSlash"),
    app.indexOf("function updateToolCard"));
  assert.match(runner, /landFind\(state\.find\.hits\.length - 1, 0\)/);
  assert.match(runner, /Nothing to step through/);
  assert.match(runner, /Find is already closed/);
  /* Stepping keeps focus in the composer (no openFind). */
  assert.ok(!runner.slice(runner.indexOf("Nothing to step"))
    .includes("openFind"));
});

test("every verb acts immediately mid-turn, custom wins", () => {
  const queue = app.slice(app.indexOf("function queueSubmit"),
    app.indexOf("function holdQueue"));
  assert.match(queue, /findMatch/);
  assert.match(queue, /cmd\.name\.toLowerCase\(\) === "find"/);
  assert.match(queue, /runFindSlash\(findMatch\[2\] \|\| ""\)/);
  assert.ok(queue.indexOf("findMatch") <
    queue.indexOf("Answer the permission prompt first"));
  assert.ok(queue.indexOf("findMatch") <
    queue.indexOf("is a local action and does not"));
});

test("slash, palette, autocomplete, Settings, DEMO wiring", () => {
  assert.match(app, /case "find":/);
  assert.match(app, /runFindSlash\(rest\);/);
  assert.match(app,
    /find: "Find in this session .* text, or status\/next\/prev\/first\/last\/close \(works mid-turn\)"/);
  assert.match(app,
    /"Find status \(this session\)", "\/find status"/);
  assert.match(app, /"Find next match", "\/find next"/);
  assert.match(app, /"Find previous match", "\/find prev"/);
  assert.match(app,
    /"Close find \(clear highlights\)", "\/find close"/);
  assert.match(html,
    /<kbd>\/find status\|next\|prev\|first\|last\|close<\/kbd>/);
  assert.match(html, /\/find -- status/);
  assert.match(html, /immediately mid-turn/);
  assert.match(app, /scene === "find-slash"/);
  assert.match(shots, /"tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
