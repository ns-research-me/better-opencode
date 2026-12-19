/* Round 153 MCP status by typing: /mcp [filter] existed
 * since round 117, but asking what is actually connected
 * meant opening the catalog and reading the cards by eye
 * (and opening it refreshes the catalog), and mid-turn
 * /mcp refused to queue — exactly when checking whether
 * a server's tools are exposed beside a long turn
 * matters. Now /mcp [status|show|hide|close|-- <filter>|
 * <filter>] (bare still opens, a filter still opens it
 * filtered) reports only the catalog already loaded,
 * changing nothing; status/hide act immediately mid-turn,
 * show/filter wait. Status opens/closes/refreshes/
 * contacts/connects/disconnects nothing and repeats no
 * filter text; hide disconnects nothing. Parser, status
 * text and runner exercised for real (stubbed DOM);
 * wiring is static contract; the DEMO scene exercises
 * the real handler in check-ui.mjs. UI-only: no core/
 * CLI/shell change (shell still uncompiled on this VM —
 * missing webkit2gtk/gtk). Run: node --test
 * "tests/ui/*.test.mjs" */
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

/* Parser + status + runner, up to the catalog opener
 * (the harness stubs openMcp/closeModal/mcpStateFor). */
const helperSrc = app.slice(app.indexOf("function parseMcpSlash"),
  app.indexOf("/* The one way into the catalog"));

function harness() {
  const modal = { hidden: true };
  const search = { value: "" };
  const toasts = [];
  const opened = [];
  const state = { mcpCatalog: null };
  const make = new Function("$", "toast", "DEMO", "state",
    "mcpStateFor", "openMcp", "closeModal",
    helperSrc +
    "\nreturn { parseMcpSlash, mcpStatusText, runMcpSlash };");
  const api = make(
    (id) => (id === "mcp-modal" ? modal : search),
    (msg) => toasts.push(msg), false, state,
    (entry) => ({ kind: entry.kind }),
    async (filter) => {
      opened.push(filter);
      if (typeof filter === "string") search.value = filter;
      modal.hidden = false;
      if (!state.mcpCatalog) {
        state.mcpCatalog = [
          { id: "filesystem", name: "Filesystem",
            description: "files", kind: "connected",
            tools: ["read", "write"] },
          { id: "github", name: "GitHub",
            description: "repos", kind: "authenticated",
            tools: [] },
          { id: "git", name: "Git", description: "repo",
            kind: "installed", tools: [] },
          { id: "notion", name: "Notion",
            description: "pages", kind: "idle", tools: [] },
        ];
      }
    },
    () => { modal.hidden = true; });
  return { ...api, modal, search, toasts, opened, state };
}

test("bare still opens; status/show/hide/close are verbs", () => {
  const h = harness();
  assert.deepEqual(h.parseMcpSlash(""),
    { action: "open", filter: null });
  assert.deepEqual(h.parseMcpSlash(null),
    { action: "open", filter: null });
  for (const arg of ["status", "STATUS", "report"]) {
    assert.deepEqual(h.parseMcpSlash(arg),
      { action: "status", filter: null }, arg);
  }
  for (const arg of ["show", "open"]) {
    assert.deepEqual(h.parseMcpSlash(arg),
      { action: "show", filter: null }, arg);
  }
  for (const arg of ["hide", "close"]) {
    assert.deepEqual(h.parseMcpSlash(arg),
      { action: "hide", filter: null }, arg);
  }
});

test("only exact single words are verbs; -- filters a verb", () => {
  const h = harness();
  assert.deepEqual(h.parseMcpSlash("status please"),
    { action: "open", filter: "status please" });
  assert.deepEqual(h.parseMcpSlash("-- status"),
    { action: "open", filter: "status" });
  assert.deepEqual(h.parseMcpSlash("-- hide"),
    { action: "open", filter: "hide" });
  assert.deepEqual(h.parseMcpSlash("--locked"),
    { action: "open", filter: "--locked" });
  assert.deepEqual(h.parseMcpSlash("github"),
    { action: "open", filter: "github" });
  const err = h.parseMcpSlash("--").error;
  assert.match(err, /-- needs the filter text after it/);
  assert.match(err, /Nothing was opened/);
});

test("invalid filters still refuse unrepeated", async () => {
  const h = harness();
  const err = h.parseMcpSlash("x".repeat(101)).error;
  assert.match(err, /101 characters; keep it under 100/);
  assert.ok(!err.includes("xxxx"),
    "argument must not be echoed");
  assert.equal(await h.runMcpSlash("x".repeat(101)), false);
  assert.equal(h.modal.hidden, true);
  assert.deepEqual(h.opened, []);
  assert.match(h.parseMcpSlash("---").error,
    /needs a word to filter by/);
});

test("status text counts loaded state, honest scope", () => {
  const h = harness();
  const open = h.mcpStatusText({ open: true, demo: false,
    servers: [
      { name: "Filesystem", kind: "connected", tools: 2 },
      { name: "GitHub", kind: "authenticated", tools: 0 },
      { name: "Git", kind: "installed", tools: 0 },
      { name: "Notion", kind: "waiting", tools: 0 },
      { name: "Sentry", kind: "error", tools: 0 },
      { name: "Linear", kind: "idle", tools: 0 },
    ] });
  assert.match(open,
    /^MCP: catalog open — 1 connected \(Filesystem \(2 tools\)\), 1 signed in but not connected \(GitHub\), 1 installed, not connected, 1 connecting\/waiting for sign-in, 1 with a connection error of 6 servers \(catalog \+ installed\) already loaded\./);
  assert.match(open,
    /nothing was opened, closed, refreshed, contacted, connected or disconnected/);
  const hidden = h.mcpStatusText({ open: false, demo: true,
    hasFilter: true, shown: 1,
    servers: [{ name: "Filesystem", kind: "connected",
      tools: 0 }] });
  assert.match(hidden, /^MCP: catalog hidden — 1 connected/);
  assert.match(hidden, /A filter is set, showing 1 of 1/);
  assert.match(hidden, /filter text is not repeated/);
  assert.match(hidden, /put away, not disconnected/);
  assert.match(hidden, /DEMO: mock catalog, nothing connects/);
  const notLoaded = h.mcpStatusText({ open: false,
    servers: null, demo: false });
  assert.match(notLoaded, /has not loaded yet/);
  assert.match(notLoaded, /not proof nothing is connected/);
  assert.doesNotMatch(notLoaded, /0 connected/);
  const many = h.mcpStatusText({ open: true, demo: false,
    servers: Array.from({ length: 9 }, (_, i) =>
      ({ name: "srv" + i, kind: "connected", tools: 0 })) });
  assert.match(many, /9 connected/);
  assert.match(many, /… \(9 total\)/);
});

test("runner: status loads nothing, hide disconnects nothing", async () => {
  const h = harness();
  assert.equal(await h.runMcpSlash("status"), true);
  assert.equal(h.modal.hidden, true);
  assert.equal(h.state.mcpCatalog, null);
  assert.deepEqual(h.opened, []);
  assert.match(h.toasts.at(-1), /has not loaded yet/);
  assert.equal(await h.runMcpSlash("hide"), true);
  assert.match(h.toasts.at(-1), /already hidden/);
  assert.match(h.toasts.at(-1), /Nothing was disconnected/);
  assert.equal(await h.runMcpSlash("show"), true);
  assert.equal(h.modal.hidden, false);
  assert.match(h.toasts.at(-1), /opening connects nothing/);
  assert.equal(await h.runMcpSlash("show"), true);
  assert.match(h.toasts.at(-1), /already open/);
  assert.equal(await h.runMcpSlash("status"), true);
  assert.equal(h.modal.hidden, false);
  assert.match(h.toasts.at(-1),
    /^MCP: catalog open — 1 connected \(Filesystem \(2 tools\)\)/);
  assert.equal(await h.runMcpSlash("close"), true);
  assert.equal(h.modal.hidden, true);
  assert.match(h.toasts.at(-1), /disconnects nothing/);
  assert.equal(await h.runMcpSlash("status"), true);
  assert.match(h.toasts.at(-1), /^MCP: catalog hidden/);
  /* A filter still opens filtered, verbatim. */
  assert.equal(await h.runMcpSlash("-- status"), true);
  assert.equal(h.search.value, "status");
  assert.match(h.toasts.at(-1), /filtered to “status”/);
  /* Status never repeats the filter text. */
  h.search.value = "secret-filter";
  assert.equal(await h.runMcpSlash("status"), true);
  assert.ok(!h.toasts.at(-1).includes("secret-filter"),
    "filter text must not be repeated");
  assert.match(h.toasts.at(-1), /A filter is set, showing 0 of 4/);
});

test("mid-turn queue path: status/hide now, show/filter wait", () => {
  assert.match(app, /Round 153: \/mcp status and hide act immediately/);
  assert.match(app, /const mcpMatch = \/\^\\\/\(mcp\)/);
  assert.match(app, /runMcpSlash\(mcpMatch\[2\] \|\| ""\)/);
  /* Custom Markdown /mcp still wins and queues verbatim. */
  assert.match(app,
    /cmd\.name\.toLowerCase\(\) === "mcp"\)\) \{\s*const parsed = parseMcpSlash/);
  /* Show/filter keep their text; invalid keeps its text. */
  assert.match(app, /opens the catalog \\u2014 wait for this turn/);
  assert.match(app,
    /parsed\.error \+ " Your text stays in the composer\."/);
});

test("palette, autocomplete, Settings and DEMO scene wiring", () => {
  assert.match(app, /mcp: "MCP servers/);
  assert.match(app,
    /status, show, hide, close, or a filter \(connects nothing; status\/hide work mid-turn\)/);
  assert.match(app,
    /add\("action", "Open MCP servers", "\/mcp show",\s*\(\) => runMcpSlash\("show"\)/);
  assert.match(app,
    /add\("action", "MCP status \(connected servers\)",\s*"\/mcp status", \(\) => runMcpSlash\("status"\)/);
  assert.match(app, /case "mcp": \{/);
  assert.match(app, /runMcpSlash\(rest\)/);
  assert.match(html,
    /<kbd>\/mcp \[status\|show\|hide\|close\|filter\]<\/kbd>/);
  assert.match(html, /disconnect nothing<\/strong>/);
  assert.match(html, /immediately mid-turn<\/strong> like <kbd>\/terminal status<\/kbd>/);
  assert.match(html, /\/mcp status\/hide, \/permissions status\/hide, \/settings status\/hide, \/usage status\/hide, \/connect status, \/model status\/switch and \/variant status\/level and \/language status\/switch, \/project status, \/worktree status and \/sessions status and \/attach status\/remove\/clear management/);
  assert.match(app, /scene === "mcp-status"/);
  assert.match(app, /queueSubmit\("\/mcp status"\)/);
  assert.match(app, /queueSubmit\("\/mcp show"\)/);
  assert.match(shots, /"terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
});
