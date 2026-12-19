/* Round 124 project by typing: the project folder was the
 * sidebar Change… button and a palette entry only, so
 * typing /project went to the model as a prompt. Now
 * /project [show|pick|change] (alias /folder) reports the
 * session's binding bare, and pick opens the same native
 * picker through the one guarded pickProjectFolder. A typed
 * path refuses unrepeated — the picker is how a folder is
 * chosen and checked. Parser and report exercised for real;
 * wiring is static contract; the DEMO scene exercises the
 * real handler in check-ui.mjs. UI-only: no core/CLI/shell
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

const helperSrc = app.slice(app.indexOf("function parseProjectSlash"),
  app.indexOf("/* Round 123: /sidebar"));
const make = new Function(helperSrc +
  "\nreturn { parseProjectSlash, projectStatusText };");
const h = make();

test("no argument (or show/status) reports, changing nothing", () => {
  for (const arg of ["", "   ", null, "show", "STATUS", "where"]) {
    assert.deepEqual(h.parseProjectSlash(arg), { action: "show" },
      String(arg));
  }
});

test("pick/change/choose open the picker", () => {
  for (const arg of ["pick", "PICK", "change", "choose"]) {
    assert.deepEqual(h.parseProjectSlash(arg), { action: "pick" }, arg);
  }
});

test("a typed path or junk refuses with usage, unrepeated", () => {
  for (const arg of ["~/secret/path", "/etc/passwd", "frobnicate",
                     "pick please", "--locked"]) {
    const err = h.parseProjectSlash(arg).error;
    assert.match(err, /\/project takes status/);
    assert.match(err, /a typed path is not/);
    assert.match(err, /Nothing was changed/);
    assert.ok(!err.includes(arg), "argument must not be echoed");
  }
});

test("report names the folder and what picking would do", () => {
  const text = h.projectStatusText(
    { project_path: "~/projects/parser" }, null, false);
  assert.match(text, /^Project folder: ~\/projects\/parser\./);
  assert.match(text, /retargets this session/);
  assert.match(text, /transcript stays, no files move/);
  assert.match(text, /next turn's tools root in the new folder/);
  assert.doesNotMatch(text, /worktree/);
  assert.doesNotMatch(text, /DEMO/);
});

test("report names a worktree binding and its clearing", () => {
  const text = h.projectStatusText({
    project_path: "~/projects/parser.boc-worktrees/exp",
    worktree_repo: "~/projects/parser",
    worktree_branch: "boc/exp",
  }, null, true);
  assert.match(text, /bound to worktree boc\/exp of ~\/projects\/parser/);
  assert.match(text, /picking another folder clears that binding/);
  assert.match(text, /checkout and branch stay on disk/);
  assert.match(text, /DEMO: mock path, the picker is disabled/);
});

test("no folder / no session reports honestly, never invents one", () => {
  assert.match(h.projectStatusText({}, null, false),
    /no project folder reported yet.*working directory/);
  assert.match(h.projectStatusText(null, null, false),
    /No session is open and no project folder is picked yet/);
  assert.match(h.projectStatusText(null, "/tmp/next", false),
    /Project folder for the next session: \/tmp\/next\./);
});

test("built-ins, autocomplete info and palette are wired", () => {
  assert.match(app,
    /"search", "sidebar", "project", "folder",\s*"worktree", "worktrees", "queue", "attach", "history", "notify", "tray",\s*"update", "updates", "setup", "wizard", "onboarding", "voice", "status", "mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /project: "Project folder/);
  assert.match(app, /folder: "Project folder/);
  assert.match(app,
    /add\("action", "Show project folder", "\/project",/);
  assert.match(app,
    /add\("action", "Change project folder…", "\/project pick",/);
  /* Custom-command precedence + queue refusal come from the
   * one BUILTIN_SLASH list, as for every built-in. */
  assert.match(app, /BUILTIN_SLASH\.includes\(slash\[1\]\.toLowerCase\(\)\)/);
});

test("one guarded picker; Settings documents it; DEMO scene", () => {
  assert.match(app, /case "project": case "folder": \{/);
  assert.match(app, /pickProjectFolder\(\)\.catch/);
  assert.match(app,
    /\$\("pick-project"\)\.addEventListener\("click", \(\) => pickProjectFolder\(\)\)/);
  /* Guards moved into the shared path: DEMO, missing shell
   * command and mid-turn all toast instead of silent return. */
  assert.match(app, /DEMO: the folder picker needs the desktop/);
  assert.match(app, /Wait for the current turn to finish before/);
  assert.doesNotMatch(app,
    /if \(DEMO \|\| state\.caps\.pickProjectFolder === false\) return;/);
  assert.match(html, /<kbd>\/project \[status\|show\|pick\]<\/kbd>/);
  assert.match(html, /typed path is <strong>not accepted<\/strong>/);
  assert.match(html, /\/search \/sidebar \/project \/folder \/worktree \/worktrees \/queue \/attach \/history \/notify \/tray \/update \/updates \/setup \/wizard \/onboarding \/voice \/status \/mode \/context \/drafts \/jump \/archived \/pinned\)/);
  assert.match(app, /scene === "project-slash"/);
  assert.match(app, /runBuiltinSlash\("\/project ~\/secret\/path"\)/);
  assert.match(app, /runBuiltinSlash\("\/project pick"\)/);
  assert.match(shots,
    /"undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
