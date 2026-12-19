/* Round 106 /remember: saving a durable fact meant opening
 * Settings, or asking the model and hoping it called the gated
 * remember tool (a billed turn, a permission prompt, impossible
 * in Plan mode). Typing /remember <note> now calls the same
 * add_memory backend as the Settings form directly — typing it
 * is the consent. Scope flags count only leading, so a note
 * mentioning --locked keeps its words; an unknown leading flag
 * refuses instead of being saved as note text, and -- makes a
 * leading --word literal. The parser is exercised for real by
 * extracting it; wiring is static contract (the Tauri shell
 * cannot compile on the dev VM — missing webkit2gtk/gtk); the
 * DEMO scene exercises the real handler in check-ui.mjs.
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

const helperSrc = app.slice(app.indexOf("function parseRememberSlash"),
  app.indexOf("/* The one direct memory append"));
const parse = new Function(helperSrc + "\nreturn parseRememberSlash;")();

test("project is the default scope; --user/--project are explicit", () => {
  assert.deepEqual(parse("Tests must run with --locked"),
    { scope: "project", note: "Tests must run with --locked" });
  assert.deepEqual(parse("--user Prefers short answers"),
    { scope: "user", note: "Prefers short answers" });
  assert.deepEqual(parse("--project Parser is strict"),
    { scope: "project", note: "Parser is strict" });
});

test("a --word inside the note stays note text", () => {
  assert.deepEqual(parse("the --user flag means all projects"),
    { scope: "project", note: "the --user flag means all projects" });
  assert.deepEqual(parse("--user never pass --force to the deploy"),
    { scope: "user", note: "never pass --force to the deploy" });
});

test("-- makes a leading --word literal", () => {
  assert.deepEqual(parse("-- --locked is required here"),
    { scope: "project", note: "--locked is required here" });
  assert.deepEqual(parse("--user -- --force is banned"),
    { scope: "user", note: "--force is banned" });
});

test("unknown, duplicate and conflicting scope flags refuse", () => {
  assert.match(parse("--bogus never saved").error,
    /does not know --bogus.*Nothing was written/s);
  assert.match(parse("--user --user x").error, /--user given twice/);
  assert.match(parse("--user --project x").error, /one scope/);
  assert.match(parse("--project --user x").error, /one scope/);
});

test("empty and over-long notes refuse with the usage/count", () => {
  assert.match(parse("").error, /Usage: \/remember/);
  assert.match(parse("--user").error, /Usage: \/remember/);
  assert.match(parse("--").error, /Usage: \/remember/);
  assert.match(parse("x".repeat(1001)).error, /1001 characters/);
  assert.equal(parse("x".repeat(1000)).note.length, 1000);
});

test("built-in, autocomplete info and palette fill are wired", () => {
  assert.match(app, /"details", "find", "remember",/);
  assert.match(app, /remember: "Memory \\u2014 status reports/);
  assert.match(app, /add\("action", "Add a memory note\\u2026", "\/remember"/);
  assert.match(app, /input\.value = "\/remember ";/);
});

test("slash and Settings share one addMemoryNote backend call", () => {
  assert.match(app, /case "remember": \{/);
  assert.match(app, /addMemoryNote\(parsed\.scope, parsed\.note\)/);
  assert.match(app, /addMemoryNote\(\$\("memory-scope"\)\.value, note\)/);
  assert.equal(app.match(/invoke\("add_memory"/g).length, 1);
  /* DEMO dedupes like core instead of always claiming added. */
  assert.match(app, /memoryNotes: \{ project: \[\], user: \[\] \}/);
  assert.match(app, /Already in " \+ scope \+ " memory/);
});

test("Settings documents it; DEMO scene is registered", () => {
  assert.match(html, /<kbd>\/remember \[status\|note\]<\/kbd>/);
  assert.match(html, /works in Plan mode/);
  assert.match(html, /\/details \/find \/remember \/connect \/variant \/effort \/language \/lang \/pin/);
  assert.match(app, /scene === "remember-slash"/);
  assert.match(app, /"\/remember Tests must run with --locked"/);
  assert.match(shots, /"slash-typo",\s*"remember-slash",\s*"connect-slash",\s*"variant",\s*"language",\s*"settings-section",\s*"tasks-slash",\s*"model-slash",\s*"search-slash", "export-format", "export-sanitize-desktop", "new-title", "resume-slash",\s*"mcp-slash", "diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
