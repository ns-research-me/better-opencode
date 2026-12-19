/* Round 142 edit by typing: editing a prompt was its
 * hover Edit button only, so typing /edit went to the
 * model as a billed prompt, and reaching an earlier
 * prompt's editor meant scrolling to it and hunting the
 * hover actions. Now /edit [prompt <n>|<n>|first|last]
 * opens that prompt's inline editor (bare = latest, the
 * /jump prompt numbering); opening changes nothing, only
 * Save & re-run truncates and re-runs. One editor at a
 * time, shared with the hover button. Parser and toast
 * text exercised for real; wiring is static contract;
 * the DEMO scene exercises the real handlers in
 * check-ui.mjs. UI-only; shell still uncompiled on this
 * VM (missing webkit2gtk/gtk), its edit_message already
 * existed, so no shell change was needed.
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

const helperSrc = app.slice(app.indexOf("function parseEditSlash"),
  app.indexOf("async function runEditSlash"));
const make = new Function(helperSrc +
  "\nreturn { parseEditSlash, editSlashText };");
const n = make();

test("bare, last and latest edit the latest prompt", () => {
  for (const arg of ["", "   ", "last", "LATEST"]) {
    assert.deepEqual(n.parseEditSlash(arg),
      { action: "last" }, arg);
  }
});

test("prompt <n>, a bare number and first name one", () => {
  assert.deepEqual(n.parseEditSlash("prompt 1"),
    { action: "prompt", prompt: 1 });
  assert.deepEqual(n.parseEditSlash("PROMPT 12"),
    { action: "prompt", prompt: 12 });
  assert.deepEqual(n.parseEditSlash("2"),
    { action: "prompt", prompt: 2 });
  assert.deepEqual(n.parseEditSlash("first"),
    { action: "prompt", prompt: 1 });
});

test("replacement words refuse, unrepeated", () => {
  for (const arg of ["fix the parser",
                     "fix the frobnicate-secret",
                     "prompt two", "prompt 2 please",
                     "-1", "2.5", "prompt"]) {
    const err = n.parseEditSlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /Usage: \/edit \[prompt <n>\]/);
    assert.match(err, /replacement text goes in the editor/);
    assert.match(err, /Nothing was opened/);
    assert.ok(!err.includes("secret"),
      "words must not be echoed");
    assert.ok(!err.includes("parser"),
      "words must not be echoed");
  }
});

test("prompt 0 refuses, unrepeated", () => {
  for (const arg of ["0", "prompt 0"]) {
    const err = n.parseEditSlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /first\s+is 1/);
    assert.match(err, /Nothing was opened/);
  }
});

test("toast states opening changes nothing", () => {
  const text = n.editSlashText(1, 3, false);
  assert.match(text, /Editing prompt 1 of 3/);
  assert.match(text, /opening the editor changed nothing/);
  assert.match(text, /Save & re-run discards everything after/);
  assert.match(text, /Cancel or Esc keeps the transcript/);
  assert.ok(!text.includes("DEMO"));
  assert.match(n.editSlashText(3, 3, true),
    /DEMO: mock transcript, nothing persists/);
});

test("one editor at a time, shared with the hover button", () => {
  /* The guard lives in startEditMessage, so the button,
   * /edit and the palette cannot stack editors and strand
   * unsaved text under a truncating save. */
  const start = app.slice(app.indexOf("function startEditMessage"),
    app.indexOf("function parseEditSlash"));
  assert.match(start, /querySelector\("\.msg-edit textarea"\)/);
  assert.match(start, /An editor is already open/);
  assert.match(start, /return false;/);
  assert.match(start, /return true;/);
  assert.match(app,
    /editBtn\.addEventListener\("click", \(\) => startEditMessage\(wrap\)\)/);
});

test("run guards: busy, empty, past-end, landing", () => {
  const run = app.slice(app.indexOf("async function runEditSlash"),
    app.indexOf("/* Drop `el`"));
  assert.match(run, /Wait for the current turn to finish before/);
  assert.match(run, /Nothing to edit/);
  assert.match(run, /No prompt number/);
  assert.match(run, /landOnPrompt\(prompts, prompt - 1\)/);
  assert.match(run, /startEditMessage\(prompts\[prompt - 1\]\)/);
  /* Rendered prompts with ordinals only: compaction
   * summaries are not prompts, matching /jump. */
  assert.match(run, /\.msg\.user\[data-user-ordinal\]/);
});

test("slash, palette, autocomplete, Settings, DEMO wiring", () => {
  assert.match(app, /"retry", "edit", "fork"/);
  assert.match(app, /case "edit": \{/);
  assert.match(app, /runEditSlash\(rest\)/);
  assert.match(app, /edit: "Edit a prompt/);
  assert.match(app, /"Edit latest prompt", "\/edit"/);
  assert.match(app, /"Edit prompt\\u2026", "\/edit prompt <n>"/);
  assert.match(html, /\/help \/retry \/edit \/fork/);
  assert.match(html,
    /<kbd>\/edit \[prompt &lt;n&gt;\]<\/kbd>/);
  assert.match(html, /opening it changes nothing/);
  assert.match(html, /one editor at a time/);
  assert.match(app, /scene === "edit-slash"/);
  assert.match(shots, /"fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
