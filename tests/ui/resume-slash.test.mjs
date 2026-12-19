/* Round 116 resume by typing: switching to a session you
 * can name meant the sidebar, Ctrl+O search or palette
 * typing, and /resume <name> was refused as a no-argument
 * built-in (round 104). Now /resume [title-or-id] (and
 * /sessions [title-or-id]) resolve against the sessions
 * already listed — exact id, exact title, unique id prefix
 * (4+), unique all-tokens title/project/branch match —
 * while ambiguous and unknown arguments refuse unrepeated
 * and switch nothing. Bare still opens session search;
 * message bodies stay /search's job; an archived session
 * resumes still archived. Resolver exercised for real by
 * extracting it; wiring is static contract; the DEMO scene
 * exercises the real handler in check-ui.mjs. UI-only: no
 * core/CLI/shell change (shell still uncompiled on this
 * VM — missing webkit2gtk/gtk).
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

const helperSrc = app.slice(app.indexOf("function resolveResumeSlash"),
  app.indexOf("/* The one resume switch"));
const resolve = new Function(helperSrc + "\nreturn resolveResumeSlash;")();

/* Mirrors the DEMO sessions, plus state flags. */
const SESSIONS = [
  { id: "11111111-aaaa", title: "Fix the failing parser test",
    project_path: "~/projects/parser", pinned: true },
  { id: "22222222-bbbb", title: "Add MCP one-click connect",
    project_path: "~/projects/parser" },
  { id: "33333333-cccc", title: "parser experiment",
    project_path: "~/projects/parser.boc-worktrees/parser-experiment",
    worktree_branch: "boc/parser-experiment", archived: true },
];

test("no argument opens session search, as before", () => {
  assert.deepEqual(resolve("", SESSIONS), { picker: true });
  assert.deepEqual(resolve("   ", SESSIONS), { picker: true });
  assert.deepEqual(resolve(null, SESSIONS), { picker: true });
});

test("exact id, exact title and unique id prefix win", () => {
  assert.equal(resolve("22222222-bbbb", SESSIONS).session.id,
    "22222222-bbbb");
  assert.equal(resolve("add mcp one-click connect", SESSIONS)
    .session.id, "22222222-bbbb");
  /* Exact title beats the ambiguous token tier. */
  assert.equal(resolve("parser experiment", SESSIONS).session.id,
    "33333333-cccc");
  assert.equal(resolve("3333", SESSIONS).session.id, "33333333-cccc");
  /* Under the 4-character prefix floor it is a title word. */
  assert.match(resolve("333", SESSIONS).error,
    /No listed session matches/);
});

test("a unique all-tokens match resolves, separators forgiven", () => {
  assert.equal(resolve("mcp connect", SESSIONS).session.id,
    "22222222-bbbb");
  assert.equal(resolve("failing parser", SESSIONS).session.id,
    "11111111-aaaa");
  /* Project path and worktree branch are matchable too. */
  assert.equal(resolve("worktrees experiment", SESSIONS).session.id,
    "33333333-cccc");
  assert.equal(resolve("boc/parser-experiment", SESSIONS).session.id,
    "33333333-cccc");
});

test("ambiguous refuses, listing matches, argument unrepeated", () => {
  const err = resolve("parser", SESSIONS).error;
  assert.match(err, /matches 3 listed sessions/);
  assert.match(err, /Fix the failing parser test” \[11111111\] \(pinned\)/);
  assert.match(err, /parser experiment” \[33333333\] \(archived\)/);
  assert.match(err, /exact session id/);
  assert.match(err, /Nothing was changed/);
  assert.ok(!err.includes("“parser”"), "argument must not be echoed");
  /* Duplicate exact titles are ambiguous, never a guess. */
  const dupes = [
    { id: "aaaaaaaa-1", title: "Same name" },
    { id: "bbbbbbbb-2", title: "Same name", archived: true },
  ];
  assert.match(resolve("Same name", dupes).error,
    /matches 2 listed sessions/);
});

test("unknown refuses unrepeated; listed-only scope stated", () => {
  const err = resolve("sk-secret-looking-thing", SESSIONS).error;
  assert.match(err, /No listed session matches/);
  assert.match(err, /fetches nothing/);
  assert.match(err, /does not search message bodies/);
  assert.match(err, /\/search <text>/);
  assert.match(err, /Bare \/resume opens session search/);
  assert.ok(!err.includes("sk-secret"), "argument must not be echoed");
  /* No sessions at all, term-less and over-long refuse too. */
  assert.match(resolve("parser", []).error, /No sessions to resume/);
  assert.match(resolve("---", SESSIONS).error,
    /letters or digits/);
  const long = resolve("x".repeat(501), SESSIONS).error;
  assert.match(long, /500 characters max/);
  assert.ok(!long.includes("xxxx"), "argument must not be echoed");
});

test("several id-prefix hits do not block a unique title match", () => {
  const rows = [
    { id: "cafe1111-a", title: "Cafe menu copy" },
    { id: "cafe2222-b", title: "Billing export" },
  ];
  assert.equal(resolve("cafe", rows).session.id, "cafe1111-a");
  /* With no title match either, the prefix ambiguity is named. */
  const rows2 = [
    { id: "cafe1111-a", title: "Menu copy" },
    { id: "cafe2222-b", title: "Billing export" },
  ];
  assert.match(resolve("cafe", rows2).error,
    /matches 2 listed sessions/);
});

test("one shared switch; guards and archived honesty", () => {
  assert.match(app, /function resumeSession\(session\)/);
  assert.match(app, /case "sessions": case "resume": \{/);
  /* Round 163: one shared runner owns picker/status/
   * resume; the resolver still refuses unrepeated. */
  assert.match(app, /runSessionsSlash\(rest\)/);
  assert.match(app, /if \(parsed\.picker\) \{ openSessionSearch\(null\); return true; \}/);
  assert.match(app, /const pending = resumeSession\(parsed\.session\);/);
  /* Same switch a sidebar click uses, serialised with cycling. */
  assert.match(app, /await selectSession\(session\.id\);/);
  assert.match(app, /state\.sessionCycleChain = \(state\.sessionCycleChain \|\|/);
  /* Mid-turn / rename / already-there refusals. */
  assert.match(app, /Wait for the current turn to finish before " \+\s*"switching sessions\./);
  assert.match(app, /Finish renaming this session first/);
  assert.match(app, /Already in \\u201c/);
  /* Archived stays archived; no prompt is sent. */
  assert.match(app, /if \(session\.archived\) state\.showArchived = true;/);
  assert.match(app, /it is still archived/);
  assert.match(app, /Switching sends no prompt/);
  /* /sessions and /resume left the round-104 guard
   * (/mcp left in round 117, /diff in round 118; two remain after round 120 after round 119). */
  /* Round 121: the round-104 guard is gone entirely (/undo /redo were last). */
  assert.doesNotMatch(app, /const NO_ARG_SLASH/);
});

test("palette, Settings docs and DEMO scene listed", () => {
  assert.match(app, /"Resume session by name\\u2026", "\/resume <title>"/);
  assert.match(app, /input\.value = "\/resume ";/);
  assert.match(app,
    /resume: "Resume a session \\u2014 status reports the loaded list \(works mid-turn\)/);
  assert.match(html, /<kbd>\/sessions \[status\|title-or-id\]<\/kbd>/);
  assert.match(html, /already listed<\/strong> in the sidebar, archived included/);
  assert.match(html, /does not search message bodies/);
  assert.match(html, /still archived<\/strong>/);
  assert.doesNotMatch(html,
    /take no argument \(<kbd>\/sessions<\/kbd>/);
  assert.match(app, /scene === "resume-slash"/);
  assert.match(app, /runBuiltinSlash\("\/resume parser"\)/);
  assert.match(app, /runBuiltinSlash\("\/resume parser experiment"\)/);
  assert.match(shots, /"export-format", "export-sanitize-desktop", "new-title", "resume-slash",\s*"mcp-slash", "diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
