/* Round 136 context by typing: what project instructions,
 * memory, skills, hooks and custom commands are in force was
 * a Settings section only, and typing /context went to the
 * model as a billed prompt. Now /context
 * [status|refresh|open|commands] reports counts/names from
 * the same discovery Settings lists, refresh re-discovers,
 * open/commands go to Settings. Listing only: no model
 * contacted, no hook runs, bodies/hook commands not
 * repeated. Parser and report text exercised for real;
 * wiring is static contract; the DEMO scene exercises the
 * real handlers in check-ui.mjs. UI-only: no core/CLI/shell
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

const helperSrc = app.slice(app.indexOf("function parseContextSlash"),
  app.indexOf("async function runContextSlash"));
const make = new Function(helperSrc +
  "\nreturn { parseContextSlash, contextStatusText };");
const n = make();

const ctx = {
  instructions: [{ scope: "project", truncated: false }],
  memory: [{ scope: "project", truncated: true },
           { scope: "user", truncated: false }],
  skills: [{ name: "review" }, { name: "release-notes" }],
  hooks: [{ enabled: true }, { enabled: false }],
  errors: [{ kind: "skill" }], hook_warnings: [],
  project_hooks_enabled: false,
  project_root: "~/projects/parser",
};

test("bare, status, show and report report the listing", () => {
  for (const arg of ["", "   ", null, "status", "STATUS",
                     "show", "report"]) {
    assert.deepEqual(n.parseContextSlash(arg),
      { action: "status" }, String(arg));
  }
});

test("refresh, open and commands are explicit verbs", () => {
  assert.deepEqual(n.parseContextSlash("refresh"),
    { action: "refresh" });
  assert.deepEqual(n.parseContextSlash(" RELOAD "),
    { action: "refresh" });
  assert.deepEqual(n.parseContextSlash("open"),
    { action: "open" });
  assert.deepEqual(n.parseContextSlash("settings"),
    { action: "open" });
  assert.deepEqual(n.parseContextSlash("commands"),
    { action: "commands" });
});

test("unknown and extra words refuse, unrepeated", () => {
  for (const arg of ["frobnicate-secret", "open please",
                     "status now", "enable-hooks", "edit"]) {
    const err = n.parseContextSlash(arg).error;
    assert.ok(err, arg);
    assert.match(err,
      /Usage: \/context \[status\|refresh\|open\|commands\]/);
    assert.match(err, /Nothing was opened, changed or sent/);
    assert.ok(!err.includes("secret"), "word must not be echoed");
  }
});

test("report counts everything, names skills and commands", () => {
  const text = n.contextStatusText(ctx, {
    customCommands: [{ name: "review" }, { name: "explain" }],
  });
  assert.match(text, /Project context for ~\/projects\/parser —/);
  assert.match(text, /1 instruction file, 2 memory files/);
  assert.match(text, /2 skills \(review, release-notes\)/);
  assert.match(text, /1\/2 hooks active \(project hooks disabled\)/);
  assert.match(text, /2 custom commands \(\/review, \/explain\)/);
  assert.match(text, /1 file truncated/);
  assert.match(text, /1 skipped\/warning \(see Settings\)/);
  assert.ok(!text.includes("DEMO"));
});

test("report states listing-only scope, no bodies repeated", () => {
  const text = n.contextStatusText(ctx, { customCommands: [] });
  assert.match(text, /Listing only: no model was contacted/);
  assert.match(text, /no hook ran and nothing was changed/);
  assert.match(text, /bodies, previews and hook commands are not repeated/);
  assert.match(text, /next turn re-discovers context itself/);
  assert.match(text, /refresh only updates this listing/);
  assert.match(text, /0 custom commands/);
});

test("unavailable and not-loaded are not dressed as empty", () => {
  const un = n.contextStatusText(null, { unavailable: true });
  assert.match(un, /no list_project_context command/);
  assert.match(un, /not the same as none existing/);
  const nl = n.contextStatusText(null, {});
  assert.match(nl, /not loaded yet/);
  const empty = n.contextStatusText(
    { instructions: [], memory: [], skills: [], hooks: [] },
    { customUnavailable: true });
  assert.match(empty, /0 instruction files, 0 memory files, 0 skills/);
  assert.match(empty, /0\/0 hooks active/);
  assert.match(empty, /custom commands unavailable/);
  assert.ok(!empty.includes("project hooks"));
});

test("long name lists cap at six with a remainder", () => {
  const many = { ...ctx,
    skills: Array.from({ length: 9 }, (_, i) => ({ name: "s" + i })) };
  const text = n.contextStatusText(many, { demo: true });
  assert.match(text, /9 skills \(s0, s1, s2, s3, s4, s5, \+3 more\)/);
  assert.match(text, /DEMO: mock listing/);
  assert.match(text, /nothing was read from disk/);
});

test("mid-turn path, built-ins, palette, Settings, DEMO", () => {
  /* queueSubmit runs status/refresh immediately, refuses
   * open/commands with text kept, before the typo guard,
   * and a custom Markdown /context still wins. */
  const queue = app.slice(app.indexOf("function queueSubmit"),
    app.indexOf("function holdQueue"));
  assert.ok(queue.includes("\\/(context)"));
  assert.match(queue, /cmd\.name\.toLowerCase\(\) === "context"/);
  assert.match(queue, /parsed\.action === "open"/);
  assert.ok(queue.indexOf('"(context)"') <
    queue.indexOf("refuseSlashTypo(text)"));
  assert.match(app, /"voice", "status", "mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /context: "Project context/);
  assert.match(app, /case "context": \{/);
  assert.match(app, /"Project context status", "\/context"/);
  assert.match(app, /"Refresh project context listing", "\/context refresh"/);
  assert.match(html,
    /<kbd>\/context \[status\|refresh\|open\|commands\]<\/kbd>/);
  assert.match(html, /no model is contacted, no hook runs/);
  assert.match(html, /\/voice \/status \/mode \/context \/drafts \/jump \/archived \/pinned\)/);
  assert.match(app, /scene === "context-slash"/);
  assert.match(shots, /"mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
