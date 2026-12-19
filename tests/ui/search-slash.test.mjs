/* Round 113 search by typing: full-text session search was
 * the sidebar box (Ctrl+O / Ctrl+Shift+F) and a palette
 * entry only, so typing /search went to the model as a
 * prompt and /sessions could only focus the empty box.
 * Now /search [text] puts the query in the box verbatim
 * and runs the same debounced backend search; bare focuses
 * the box with the old query selected. The text is query,
 * never flags; quotes-only and over-500 queries refuse and
 * change nothing. One openSessionSearch opener is shared
 * by /search, /sessions, both chords and the palette —
 * unhiding the sidebar first, which Ctrl+Shift+F and the
 * palette entry did not do (they focused a hidden input).
 * Parser exercised for real by extracting it; wiring is
 * static contract; the DEMO scene exercises the real
 * handler in check-ui.mjs. UI-only: no core/CLI/shell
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

const helperSrc = app.slice(app.indexOf("function parseSearchSlash"),
  app.indexOf("/* The one way into the sidebar search"));
const parse = new Function(helperSrc + "\nreturn parseSearchSlash;")();

test("bare /search focuses the box, query untouched", () => {
  assert.deepEqual(parse(""), { query: null });
  assert.deepEqual(parse("   "), { query: null });
  assert.deepEqual(parse(null), { query: null });
});

test("the text is the query verbatim, flags are words", () => {
  assert.deepEqual(parse("trailing commas"),
    { query: "trailing commas" });
  assert.deepEqual(parse('  "trailing commas" parser  '),
    { query: '"trailing commas" parser' });
  /* No flag parsing: a dash word is searched for. */
  assert.deepEqual(parse("--locked"), { query: "--locked" });
  assert.deepEqual(parse("/usr/bin"), { query: "/usr/bin" });
});

test("quotes/spaces only refuse: no searchable term", () => {
  for (const arg of ['""', '"  "', '" " "']) {
    const err = parse(arg).error;
    assert.match(err, /no searchable term/, arg);
    assert.match(err, /nothing was searched/);
    assert.match(err, /bare \/search focuses/);
  }
});

test("over 500 characters refuses, not truncated", () => {
  const err = parse("x".repeat(501)).error;
  assert.match(err, /501 characters; keep it under 500/);
  assert.match(err, /current search is unchanged/);
  assert.deepEqual(parse("x".repeat(500)),
    { query: "x".repeat(500) });
});

test("one shared opener unhides the sidebar first", () => {
  assert.match(app, /function openSessionSearch\(query\)/);
  const opener = app.slice(app.indexOf("function openSessionSearch"),
    app.indexOf("function onSessionSearchInput"));
  /* Round 123: the unhide goes through the one sidebar
   * switch, which sets both layout classes (wide
   * .sidebar-hidden off, narrow .sidebar-open on) and
   * aria-pressed — pinned in sidebar-slash.test.mjs. */
  assert.match(opener, /setSidebarVisible\(true, false\);/);
  /* A query goes through the same debounced path as typing. */
  assert.match(opener, /input\.value = query;\s*onSessionSearchInput\(\);/);
  /* Bare keeps and selects the existing query. */
  assert.match(opener, /input\.focus\(\);\s*input\.select\(\);/);
  /* Honest scope in the toast. */
  assert.match(opener, /archived sessions included/);
  assert.match(opener, /\/find searches only this session/);
  assert.match(opener, /DEMO: mock transcripts/);
});

test("/search, /sessions, chords and palette share the opener", () => {
  assert.match(app, /"permissions", "tasks", "todos", "search", "sidebar", "project", "folder",\s*"worktree", "worktrees", "queue", "attach", "history", "notify", "tray",\s*"update", "updates", "setup", "wizard", "onboarding", "voice", "status", "mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /search: "Search every session/);
  assert.match(app, /case "search": \{/);
  assert.match(app, /parseSearchSlash\(rest\)/);
  assert.match(app, /case "sessions": case "resume": \{/);
  /* Round 163: bare /sessions reaches the opener
   * through the shared runner. */
  assert.match(app, /if \(parsed\.picker\) \{ openSessionSearch\(null\); return true; \}/);
  /* Both chords route through it (hidden-sidebar fix). */
  assert.equal((app.match(/openSessionSearch\(null\)/g) || []).length, 4);
  assert.doesNotMatch(app, /\$\("session-search"\)\.focus\(\);\s*\$\("session-search"\)\.select\(\);/);
  assert.match(app, /"Search sessions & messages", "Ctrl\+O \\u00b7 \/search"/);
  assert.match(app, /"Search all sessions for\\u2026", "\/search <text>"/);
});

test("backend scope is the sidebar search, stated honestly", () => {
  /* Same invoke + limit as typing in the box. */
  assert.match(app, /invoke\("search_sessions", \{ query, limit: 50 \}\)/);
  assert.match(html, /<kbd>\/search \[status\|text\]<\/kbd>/);
  assert.match(html, /archived sessions included and flagged, at most 50 hits/);
  assert.match(html, /terms are ANDed across a session/);
  assert.match(html, /stored system messages excluded/);
  assert.match(html, /\/tasks \/todos \/search \/sidebar \/project \/folder \/worktree \/worktrees \/queue \/attach \/history \/notify \/tray \/update \/updates \/setup \/wizard \/onboarding \/voice \/status \/mode \/context \/drafts \/jump \/archived \/pinned\)/);
});

test("DEMO scene runs the real handler, hidden sidebar first", () => {
  assert.match(app, /scene === "search-slash"/);
  assert.match(app, /runBuiltinSlash\('\/search ""'\)/);
  assert.match(app, /runBuiltinSlash\('\/search "trailing commas"'\)/);
  assert.match(app, /document\.activeElement === \$\("session-search"\)/);
  assert.match(shots, /"model-slash",\s*"search-slash", "export-format", "export-sanitize-desktop", "new-title", "resume-slash",\s*"mcp-slash", "diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
