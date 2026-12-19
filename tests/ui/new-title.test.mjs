/* Round 115 named new session: /new [title] (alias /clear
 * [title]) — starting a named session was refused as a
 * no-argument built-in (round 104), so naming meant
 * create-then-rename in the sidebar while boc chat --title
 * already named one up front. Now the title is validated
 * exactly like core validate_session_title (trimmed, one
 * line, 200 chars max, refused not truncated), passed to
 * create_session (shell validates again), bare /new stays
 * untitled, and no prompt is sent. Parser exercised for
 * real; wiring/shell are static contract (shell uncompiled
 * on this VM — missing webkit2gtk/gtk); the DEMO scene
 * exercises the real handler in check-ui.mjs.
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
const shell = read("src-tauri/src/main.rs");
const core = read("crates/core/src/sessions.rs");

const helperSrc = app.slice(app.indexOf("function parseNewSlash"),
  app.indexOf("async function newSession"));
const parse = new Function(helperSrc + "\nreturn parseNewSlash;")();

test("bare /new stays untitled", () => {
  assert.deepEqual(parse(""), { title: null });
  assert.deepEqual(parse("   "), { title: null });
  assert.deepEqual(parse(null), { title: null });
});

test("a title is trimmed and kept verbatim otherwise", () => {
  assert.deepEqual(parse("Parser regression hunt"),
    { title: "Parser regression hunt" });
  assert.deepEqual(parse("  Parser  hunt  "), { title: "Parser  hunt" });
  assert.deepEqual(parse("--locked notes"), { title: "--locked notes" });
  assert.deepEqual(parse("x".repeat(200)), { title: "x".repeat(200) });
});

test("over-200 titles refuse, never truncate, create nothing", () => {
  const err = parse("x".repeat(201)).error;
  assert.match(err, /201 characters; the limit is 200/);
  assert.match(err, /refused, not/);
  assert.match(err, /no session was started/);
  /* Counted in characters, not UTF-16 units (core chars()). */
  assert.equal(parse("é".repeat(200)).title.length, 200);
  assert.match(parse("é".repeat(201)).error, /201 characters/);
});

test("control characters (a second line) refuse", () => {
  for (const bad of ["two\nlines", "tab\ttitle", "bellx"]) {
    assert.match(parse(bad).error, /must be one line/, JSON.stringify(bad));
    assert.match(parse(bad).error, /no session was started/);
  }
});

test("title reaches create_session; older shell renames instead", () => {
  assert.match(app, /if \(title\) args\.title = title;/);
  assert.match(app, /invoke\("create_session", args\)/);
  assert.match(app, /if \(title && s\.title !== title\) \{/);
  assert.match(app, /invoke\("rename_session", \{ sessionId: s\.id, title \}\)/);
  assert.match(app, /its title could not be/);
  assert.match(app, /no prompt " \+\s*"was sent/);
  /* DEMO mirrors the same validation instead of always succeeding. */
  assert.match(app, /DEMO mirrors core validate_session_title/);
  assert.match(app, /title: args\.title \? String\(args\.title\)\.trim\(\) : "New session"/);
});

test("shell validates with core before creating", () => {
  assert.match(shell, /validate_session_title,\s*\n?\s*Session, SessionSearchHit/);
  assert.match(shell, /title: Option<String>,/);
  assert.match(shell,
    /Some\(title\) => validate_session_title\(&title\)/);
  assert.match(shell, /None => "New session"\.to_string\(\)/);
  assert.match(shell, /\.create\(title, root\.to_str\(\)\)/);
  /* Pinned to core's validator so the rules cannot drift. */
  assert.match(core, /pub fn validate_session_title/);
  assert.match(core, /MAX_SESSION_TITLE_CHARS: usize = 200/);
});

test("/new and /clear left the no-argument guard (six remain now)", () => {
  const slashFn = app.slice(app.indexOf("function runBuiltinSlash(text) {"),
    app.indexOf("// ---------------------------------------------------------------- command palette"));
  /* Round 121: the round-104 guard is gone entirely (/undo /redo were last). */
  assert.doesNotMatch(app, /const NO_ARG_SLASH/);
  assert.match(slashFn, /case "new": case "clear": \{/);
  /* Round 175: the shared runner owns parse/create. */
  assert.match(slashFn, /runNewSlash\(rest\)/);
  assert.match(app, /await newSession\(parsed\.title\);/);
  assert.match(app,
    /new: "New session \\u2014 status reports/);
});

test("palette, Settings docs and DEMO scene listed", () => {
  assert.match(app, /"New named session\\u2026", "\/new <title>"/);
  assert.match(app, /input\.value = "\/new ";/);
  assert.match(html, /<kbd>\/new \[status\|title\]<\/kbd>/);
  assert.match(html, /no prompt is sent and no model is contacted/);
  assert.doesNotMatch(html,
    /take no argument \(<kbd>\/new<\/kbd>/);
  assert.match(app, /scene === "new-title"/);
  assert.match(shots, /"export-format", "export-sanitize-desktop", "new-title", "resume-slash",\s*"mcp-slash", "diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
