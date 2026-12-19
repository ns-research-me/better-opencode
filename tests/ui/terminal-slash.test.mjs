/* Round 119 terminal by typing: going to a named tab,
 * opening a titled one or clearing output meant the mouse,
 * because /terminal refused every argument (round 104) and
 * the panel only toggled. Now /terminal
 * [show|hide|new [title]|clear|<tab>] drives it from the
 * composer, bare still toggles, hiding kills nothing, and
 * "close" refuses as ambiguous (hide the panel vs kill a
 * shell) instead of guessing. Parser exercised for real by
 * extracting it; wiring is static contract; the DEMO scene
 * exercises the real handler in check-ui.mjs. UI-only: no
 * core/CLI/shell change (shell still uncompiled on this VM
 * — missing webkit2gtk/gtk). Run:
 * node --test "tests/ui/*.test.mjs" */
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

const helperSrc = app.slice(app.indexOf("function parseTerminalSlash"),
  app.indexOf("/* The one way to spawn a tab"));
const parse = new Function(helperSrc + "\nreturn parseTerminalSlash;")();
const TABS = [
  { title: "Terminal 1", alive: true },
  { title: "tests", alive: true },
  { title: "test-server", alive: false },
];

test("bare toggles; show/hide/clear are explicit", () => {
  assert.deepEqual(parse("", TABS), { action: "toggle" });
  assert.deepEqual(parse("   ", TABS), { action: "toggle" });
  assert.deepEqual(parse(null, TABS), { action: "toggle" });
  for (const word of ["show", "open", "on", "SHOW"]) {
    assert.deepEqual(parse(word, TABS), { action: "show" });
  }
  for (const word of ["hide", "off", "Hide"]) {
    assert.deepEqual(parse(word, TABS), { action: "hide" });
  }
  assert.deepEqual(parse("clear", TABS), { action: "clear" });
  /* Show/hide/new work with no tabs yet (first shell). */
  assert.deepEqual(parse("show", []), { action: "show" });
  assert.deepEqual(parse("new", []), { action: "new", title: null });
});

test("new takes an optional title, capped at core's 40", () => {
  assert.deepEqual(parse("new", TABS), { action: "new", title: null });
  assert.deepEqual(parse("new logs", TABS),
    { action: "new", title: "logs" });
  assert.deepEqual(parse("NEW  test   logs ", TABS),
    { action: "new", title: "test logs" });
  assert.deepEqual(parse("new " + "x".repeat(40), TABS),
    { action: "new", title: "x".repeat(40) });
  const err = parse("new " + "x".repeat(41), TABS).error;
  assert.match(err, /41 characters; tab titles cap at 40/);
  assert.match(err, /nothing was spawned/);
  assert.ok(!err.includes("xxxx"), "title must not be echoed");
});

test("exact title, unique substring and number select", () => {
  assert.deepEqual(parse("tests", TABS), { action: "select", index: 1 });
  assert.deepEqual(parse("TESTS", TABS), { action: "select", index: 1 });
  assert.deepEqual(parse("server", TABS), { action: "select", index: 2 });
  assert.deepEqual(parse("1", TABS), { action: "select", index: 0 });
  assert.deepEqual(parse("3", TABS), { action: "select", index: 2 });
  /* An exited tab is still selectable (output readable). */
  assert.deepEqual(parse("test-server", TABS),
    { action: "select", index: 2 });
});

test("exact title wins over keywords; duplicates need a number", () => {
  const tabs = [{ title: "new", alive: true },
    { title: "clear", alive: true }];
  assert.deepEqual(parse("new", tabs), { action: "select", index: 0 });
  assert.deepEqual(parse("clear", tabs), { action: "select", index: 1 });
  const dup = [{ title: "tests", alive: true },
    { title: "tests", alive: true }];
  const err = parse("tests", dup).error;
  assert.match(err, /exact title of 2 tabs/);
  assert.match(err, /1\. tests, 2\. tests/);
  assert.match(err, /Use the tab number/);
  assert.deepEqual(parse("2", dup), { action: "select", index: 1 });
});

test("close/kill/exit/quit refuse as ambiguous, do neither", () => {
  for (const word of ["close", "kill", "exit", "quit", "Close"]) {
    const err = parse(word, TABS).error;
    assert.match(err, /could mean hide the panel or kill/);
    assert.match(err, /\/terminal hide hides the panel/);
    assert.match(err, /shells keep running/);
    assert.match(err, /Nothing was changed/);
  }
  /* Unless a tab is literally named that. */
  assert.deepEqual(parse("close", [{ title: "close", alive: true }]),
    { action: "select", index: 0 });
});

test("ambiguous/unknown/out-of-range refuse, open nothing", () => {
  const amb = parse("test", TABS).error;
  assert.match(amb, /matches 2 tabs/);
  assert.match(amb, /2\. tests, 3\. test-server \(exited\)/);
  assert.match(amb, /nothing was opened or changed/);
  const unk = parse("secret-key-tab", TABS).error;
  assert.match(unk, /No terminal tab matches/);
  assert.match(unk, /not repeated here, in case it was a key/);
  assert.ok(!unk.includes("secret-key"), "argument must not be echoed");
  assert.match(unk, /Tabs: 1\. Terminal 1/);
  const range = parse("9", TABS).error;
  assert.match(range, /Tab numbers run 1–3/);
  assert.match(parse("0", TABS).error, /Tab numbers run 1–3/);
});

test("no tabs yet and over-long argument refuse, open nothing", () => {
  const err = parse("tests", []).error;
  assert.match(err, /No terminal tabs yet/);
  assert.match(err, /Nothing was opened/);
  const long = parse("x".repeat(101), TABS).error;
  assert.match(long, /101 characters; keep it under 100/);
  assert.ok(!long.includes("xxxx"), "argument must not be echoed");
});

test("slash case, palette, Settings docs and DEMO scene listed", () => {
  assert.match(app, /case "terminal": \{/);
  assert.match(app, /runTerminalSlash\(rest\)/);
  assert.match(app, /parseTerminalSlash\(rest, state\.terminals\)/);
  /* Hiding kills nothing; already-open/hidden say so. */
  assert.match(app, /already open/);
  assert.match(app, /already hidden/);
  assert.match(app, /shells keep running/);
  /* One spawn path, shared by slash, palette and shortcut —
   * the old palette/shortcut path spawned a second tab when
   * none existed (open spawned the first). */
  assert.match(app, /async function openNewTerminalTab\(title\) \{/);
  assert.match(app, /openNewTerminalTab\(parsed\.title\)/);
  assert.match(app, /"New terminal tab", "Ctrl\+Shift\+` \\u00b7 \/terminal new",\s*\(\) => openNewTerminalTab\(null\)/);
  assert.match(app, /openNewTerminalTab\(null\);/);
  assert.doesNotMatch(app,
    /setTerminalOpen\(true\)\.then\(async \(\) => \{\s*if \(state\.terminals\.length\) await newTerminalTab/);
  /* /terminal left the round-104 guard (two remain after round 120). */
  /* Round 121: the round-104 guard is gone entirely (/undo /redo were last). */
  assert.doesNotMatch(app, /const NO_ARG_SLASH/);
  assert.match(app, /"Go to terminal tab\\u2026", "\/terminal <tab>"/);
  assert.match(app, /input\.value = "\/terminal ";/);
  /* Round 152: status/toggle added, works mid-turn. */
  assert.match(app,
    /terminal: "Terminal panel \\u2014 bare toggles; status, show, hide, toggle, new \[title\], clear, or a tab name\/number \(works mid-turn\)"/);
  assert.match(html,
    /<kbd>\/terminal \[status\|show\|hide\|toggle\|new\|clear\|tab\]<\/kbd>/);
  assert.match(html, /hiding kills nothing/);
  assert.match(html, /already exist<\/strong>/);
  assert.doesNotMatch(html,
    /take no argument \(<kbd>\/undo<\/kbd> <kbd>\/redo<\/kbd> <kbd>\/terminal<\/kbd>/);
  assert.match(app, /scene === "terminal-slash"/);
  assert.match(app, /runBuiltinSlash\("\/terminal new logs"\)/);
  assert.match(shots, /"diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
