/* Round 110 settings by section: Settings is one long scroll
 * and /settings refused every argument (round 104), so
 * auditing an always-allow rule meant opening Settings and
 * scrolling past keys/context/commands; typing /permissions
 * went to the model as a prompt. Now /settings [section]
 * opens Settings scrolled to that heading and /permissions
 * is the direct name for the permission rules. Opening a
 * section changes nothing by itself; an unknown section
 * refuses without being repeated (it might be a pasted key)
 * and opens nothing. Parser exercised for real by extracting
 * it; wiring is static contract; the DEMO scene exercises
 * the real handler in check-ui.mjs. UI-only: no core/CLI/
 * shell change (shell still uncompiled on this VM — missing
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
const i18n = read("ui/i18n.js");
const shots = read("scripts/screenshots.mjs");

const helperSrc = app.slice(app.indexOf("const SETTINGS_SECTIONS"),
  app.indexOf("// ---------------------------------------------------------------- state + dom"));
const { parse, sections } = new Function(
  helperSrc + "\nreturn { parse: parseSettingsSlash, sections: SETTINGS_SECTIONS };")();

test("every section parses by its canonical name", () => {
  for (const [section, label, heading] of sections) {
    assert.deepEqual(parse(section),
      { action: "open", section, label, heading });
  }
  assert.equal(sections.length, 11);
});

test("aliases land on the section users mean", () => {
  assert.equal(parse("rules").section, "permissions");
  assert.equal(parse("permission").section, "permissions");
  assert.equal(parse("memory").section, "context");
  assert.equal(parse("skills").section, "context");
  assert.equal(parse("hooks").section, "context");
  assert.equal(parse("api keys").section, "keys");
  assert.equal(parse("API_KEYS").section, "keys");
  assert.equal(parse("endpoint").section, "custom");
  assert.equal(parse("keyboard").section, "shortcuts");
  assert.equal(parse("voice").section, "desktop");
  assert.equal(parse("setup").section, "wizard");
});

test("no argument is the plain open, unchanged", () => {
  assert.deepEqual(parse(""),
    { action: "open", section: null, label: "Settings",
      heading: null });
  assert.deepEqual(parse("   "),
    { action: "open", section: null, label: "Settings",
      heading: null });
  assert.deepEqual(parse(null),
    { action: "open", section: null, label: "Settings",
      heading: null });
});

test("unknown section refuses without repeating the argument", () => {
  for (const arg of ["nope-section", "sk-fake-key-shaped", "permisions"]) {
    const err = parse(arg).error;
    assert.match(err, /does not know that section/);
    assert.ok(!err.includes(arg), "argument must not be echoed");
    assert.match(err, /never paste a key in the composer/);
    assert.match(err, /Usage: \/settings \[status\|show\|hide\|close\|appearance\|language\|wizard\|keys\|custom\|context\|commands\|permissions\|desktop\|updates\|shortcuts\]/);
    assert.match(err, /Nothing was opened, changed or sent/);
  }
});

test("every heading id the parser scrolls to exists in the page", () => {
  for (const [, , heading] of sections) {
    assert.ok(html.includes('id="' + heading + '"'),
      heading + " missing from index.html");
  }
});

test("built-ins, autocomplete info and palette are wired", () => {
  assert.match(app, /"delete", "stop",\s*"permissions", "tasks", "todos", "search", "sidebar", "project", "folder",\s*"worktree", "worktrees", "queue", "attach", "history", "notify", "tray",\s*"update", "updates", "setup", "wizard", "onboarding", "voice", "status", "mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /permissions: "Permission rules/);
  assert.match(app, /settings: "Settings/);
  assert.match(app, /add\("action", t\("permissionRules"\), "\/permissions show",\s*\(\) => runPermissionsSlash\("show"\)/);
  assert.match(i18n, /permissionRules: "Permission rules"/);
  assert.match(i18n, /permissionRules: "قواعد الأذونات"/);
  /* /settings left the round-104 no-argument guard. */
  /* Round 121: the round-104 guard is gone entirely (/undo /redo were last). */
  assert.doesNotMatch(app, /const NO_ARG_SLASH/);
});

test("handler scrolls only; /permissions verbs (round 154)", () => {
  assert.match(app, /case "settings": \{/);
  assert.match(app, /case "permissions": \{/);
  assert.match(app, /openSettingsSection\(parseSettingsSlash\("permissions"\)\)/);
  assert.match(app, /heading\.scrollIntoView\(\{ block: "start" \}\)/);
  assert.match(app, /Opening this " \+\s*"section changes nothing by itself/);
  assert.match(app, /does not filter or change a rule/);
  /* Custom-command precedence + queue refusal come from the
   * one BUILTIN_SLASH list, as for every built-in. */
  assert.match(app, /BUILTIN_SLASH\.includes\(slash\[1\]\.toLowerCase\(\)\)/);
});

test("Settings documents it; DEMO scene runs the real handler", () => {
  assert.match(html, /<kbd>\/settings \[status\|show\|hide\|close\|section\]<\/kbd>/);
  assert.match(html, /<kbd>\/permissions<\/kbd> is the direct name/);
  assert.match(html, /Opening a section changes nothing by itself/);
  assert.match(html, /\/delete \/stop \/permissions \/tasks \/todos \/search \/sidebar \/project \/folder \/worktree \/worktrees \/queue \/attach \/history \/notify \/tray \/update \/updates \/setup \/wizard \/onboarding \/voice \/status \/mode \/context \/drafts \/jump \/archived \/pinned\)/);
  assert.match(app, /scene === "settings-section"/);
  assert.match(app, /runBuiltinSlash\("\/settings nope-section"\)/);
  assert.match(app, /runBuiltinSlash\("\/permissions bash"\)/);
  assert.match(app, /runBuiltinSlash\("\/permissions"\)/);
  assert.match(shots, /"variant",\s*"language",\s*"settings-section",\s*"tasks-slash",\s*"model-slash",\s*"search-slash", "export-format", "export-sanitize-desktop", "new-title", "resume-slash",\s*"mcp-slash", "diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
