/* Round 117 MCP filter by typing: finding a server meant
 * opening the catalog first and typing in its filter box,
 * because /mcp refused every argument (round 104), so the
 * name you already know could not be typed, like /model
 * before round 112. Now /mcp [filter] opens the catalog
 * already filtered (id, name, description — google-drive
 * matches by id), bare keeps the filter box as left and
 * selects it, term-less/over-100 filters refuse unrepeated
 * and open nothing, and filtering connects nothing.
 * Parser exercised for real by extracting it; wiring is
 * static contract; the DEMO scene exercises the real
 * handler in check-ui.mjs. UI-only: no core/CLI/shell
 * change (shell still uncompiled on this VM — missing
 * webkit2gtk/gtk). Run: node --test "tests/ui/*.test.mjs" */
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

const helperSrc = app.slice(app.indexOf("function parseMcpSlash"),
  app.indexOf("/* The one way into the catalog"));
const parse = new Function(helperSrc + "\nreturn parseMcpSlash;")();

test("no argument opens the catalog as before", () => {
  assert.deepEqual(parse(""), { action: "open", filter: null });
  assert.deepEqual(parse("   "), { action: "open", filter: null });
  assert.deepEqual(parse(null), { action: "open", filter: null });
});

test("filter text is verbatim, never flags", () => {
  assert.deepEqual(parse("github"),
    { action: "open", filter: "github" });
  assert.deepEqual(parse("  google drive  "),
    { action: "open", filter: "google drive" });
  assert.deepEqual(parse("google-drive"),
    { action: "open", filter: "google-drive" });
  assert.deepEqual(parse("--locked"),
    { action: "open", filter: "--locked" });
  assert.deepEqual(parse("c++"), { action: "open", filter: "c++" });
});

test("term-less filter refuses and opens nothing", () => {
  for (const bad of ["---", "!!!", '"  "']) {
    const err = parse(bad).error;
    assert.match(err, /needs a word to filter by/);
    assert.match(err, /nothing " \+\s*"was opened|nothing was opened/);
    assert.match(err, /bare \/mcp opens the catalog/);
    assert.match(err, /\/mcp status reports/);
  }
});

test("over-100 filter refuses unrepeated, count named", () => {
  const err = parse("x".repeat(101)).error;
  assert.match(err, /101 characters; keep it under 100/);
  assert.match(err, /current filter is unchanged/);
  assert.ok(!err.includes("xxxx"), "argument must not be echoed");
  assert.deepEqual(parse("x".repeat(100)),
    { action: "open", filter: "x".repeat(100) });
});

test("one opener; filter set before render, bare selects", () => {
  assert.match(app, /async function openMcp\(filter\) \{/);
  assert.match(app,
    /if \(filter != null\) \$\("mcp-search"\)\.value = filter;/);
  assert.match(app, /await refreshMcp\(\);/);
  assert.match(app, /input\.select\(\);/);
  /* Existing callers keep the bare behaviour. */
  assert.match(app, /add\("action", "Open MCP servers", "\/mcp show",/);
  assert.match(app, /\$\("open-mcp"\)\.addEventListener\("click", \(\) => openMcp\(\)\);/);
  /* A click event can never become the filter text. */
  assert.match(app, /if \(typeof filter !== "string"\) filter = null;/);
});

test("catalog filter matches id, name and description", () => {
  assert.match(app,
    /entry\.id \+ " " \+ entry\.name \+ " " \+ entry\.description/);
  /* The DEMO id google-drive is not in its name/description,
   * so the id term is what makes /mcp google-drive work. */
  assert.match(app, /id: "google-drive", name: "Google Drive"/);
});

test("slash case refuses first; filtering connects nothing", () => {
  assert.match(app, /case "mcp": \{/);
  assert.match(app, /runMcpSlash\(rest\)/);
  assert.match(app, /await openMcp\(parsed\.filter\);/);
  assert.match(app, /connects nothing; Connect on a card/);
  assert.match(app, /DEMO: mock catalog, nothing connects/);
  /* /mcp left the round-104 guard (/diff in round 118; two remain after round 120 after round 119). */
  /* Round 121: the round-104 guard is gone entirely (/undo /redo were last). */
  assert.doesNotMatch(app, /const NO_ARG_SLASH/);
});

test("palette, Settings docs and DEMO scene listed", () => {
  assert.match(app, /"Find MCP server\\u2026", "\/mcp <filter>"/);
  assert.match(app, /input\.value = "\/mcp ";/);
  assert.match(app,
    /mcp: "MCP servers \\u2014 status, show, hide, close, or a filter/);
  assert.match(html, /<kbd>\/mcp \[status\|show\|hide\|close\|filter\]<\/kbd>/);
  assert.match(html, /matches server <strong>id, name and description<\/strong>/);
  assert.match(html, /Filtering <strong>connects nothing<\/strong>/);
  assert.doesNotMatch(html,
    /take no argument \(<kbd>\/undo<\/kbd> <kbd>\/redo<\/kbd> <kbd>\/diff<\/kbd> <kbd>\/terminal<\/kbd> <kbd>\/mcp<\/kbd>/);
  assert.match(app, /scene === "mcp-slash"/);
  assert.match(app, /runBuiltinSlash\("\/mcp google-drive"\)/);
  assert.match(shots, /"resume-slash",\s*"mcp-slash", "diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
