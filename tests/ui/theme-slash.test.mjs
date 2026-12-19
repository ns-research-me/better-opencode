/* Round 147 theme by typing: /theme had explicit
 * system/light/dark since round 93, but no status — asking
 * whether the preference was system or pinned meant opening
 * Settings or toggling, which pins an explicit preference
 * and loses system — an unknown word was echoed back in the
 * refusal, it refused mid-turn, and DEMO wrote boc.theme to
 * storage. Now /theme [status|toggle|system|light|dark] —
 * bare still toggles and pins, status reports preference
 * and resolved theme separately, setting the current
 * preference says already instead of toggling, every verb
 * immediate mid-turn. Parser and status text exercised for
 * real; wiring is static contract; the DEMO scene exercises
 * the real handlers in check-ui.mjs. UI-only, no
 * core/CLI/shell change; the shell remains uncompiled on
 * this VM (missing webkit2gtk/gtk).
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

const helperSrc = app.slice(app.indexOf("function parseThemeSlash"),
  app.indexOf("function runThemeSlash"));
const make = new Function(helperSrc +
  "\nreturn { parseThemeSlash, themeStatusText };");
const n = make();

test("bare toggles; status/toggle/system/light/dark explicit", () => {
  assert.deepEqual(n.parseThemeSlash(""), { action: "toggle" });
  for (const arg of ["toggle", "flip", "TOGGLE"]) {
    assert.deepEqual(n.parseThemeSlash(arg),
      { action: "toggle" }, arg);
  }
  for (const arg of ["status", "report", "check"]) {
    assert.deepEqual(n.parseThemeSlash(arg),
      { action: "status" }, arg);
  }
  for (const arg of ["system", "auto", "SYSTEM"]) {
    assert.deepEqual(n.parseThemeSlash(arg),
      { action: "set", pref: "system" }, arg);
  }
  assert.deepEqual(n.parseThemeSlash("light"),
    { action: "set", pref: "light" });
  assert.deepEqual(n.parseThemeSlash("dark"),
    { action: "set", pref: "dark" });
});

test("unknown and extra words refuse, unrepeated", () => {
  for (const arg of ["frobnicate-secret", "dark please",
      "status quo", "--yes", "2", "on", "off"]) {
    const err = n.parseThemeSlash(arg).error;
    assert.ok(err, arg);
    assert.match(err,
      /Usage: \/theme \[status\|toggle\|system\|light\|dark\]/);
    assert.match(err, /Nothing was changed/);
    assert.ok(!err.includes("secret"), "words must not be echoed");
    assert.ok(!err.includes("frobnicate"),
      "words must not be echoed");
  }
  /* The round-93 refusal echoed the word back; it is gone. */
  assert.ok(!app.includes("is not a theme"));
});

test("status text: preference and resolved, separately", () => {
  const system = n.themeStatusText(
    { pref: "system", resolved: "dark", demo: false });
  assert.match(system, /^Theme preference is system/);
  assert.match(system, /currently resolved to dark/);
  assert.match(system, /follows the OS live/);
  assert.match(system, /bare \/theme toggles to light/);
  assert.match(system, /losing system/);
  assert.match(system, /terminal panel stays dark/);
  assert.match(system, /Stored locally as boc\.theme/);
  assert.ok(!system.includes("DEMO"));
  /* Pinned: OS changes do not move it, toggle target named. */
  const pinned = n.themeStatusText(
    { pref: "light", resolved: "light", demo: true });
  assert.match(pinned, /^Theme preference is light/);
  assert.match(pinned, /pinned explicitly/);
  assert.match(pinned, /do not move it/);
  assert.match(pinned, /\/theme system follows the OS again/);
  assert.match(pinned, /bare \/theme toggles to dark/);
  assert.match(pinned, /DEMO: nothing persists/);
  /* A junk preference reads as system, never as itself. */
  assert.match(n.themeStatusText({ pref: "junk", resolved: "x" }),
    /^Theme preference is system/);
});

test("already-set says so; DEMO stores nothing", () => {
  const fn = app.slice(app.indexOf("function applyThemePref"),
    app.indexOf("// ---------------------------------------------------------------- !shell escape"));
  assert.match(fn, /if \(!DEMO\) storageSet\("boc\.theme"/);
  assert.match(fn, /Already set: /);
  assert.match(fn, /state\.themePref === parsed\.pref/);
  /* Toggle still flips the resolved theme and pins it. */
  assert.match(fn,
    /dataset\.theme === "dark" \? "light" : "dark"/);
  assert.match(fn, /pinned explicitly; \/theme system/);
});

test("every verb acts immediately mid-turn, custom wins", () => {
  const queue = app.slice(app.indexOf("function queueSubmit"),
    app.indexOf("function holdQueue"));
  assert.match(queue, /themeMatch/);
  assert.match(queue,
    /cmd\.name\.toLowerCase\(\) === "theme"/);
  assert.match(queue, /runThemeSlash\(themeMatch\[2\] \|\| ""\)/);
  /* Before the permission refusal and the generic
   * does-not-queue refusal, like /details. */
  assert.ok(queue.indexOf("themeMatch") <
    queue.indexOf("Answer the permission prompt first"));
  assert.ok(queue.indexOf("themeMatch") <
    queue.indexOf("is a local action and does not"));
});

test("slash, palette, autocomplete, Settings, DEMO wiring", () => {
  assert.match(app, /case "theme": \{/);
  assert.match(app, /runThemeSlash\(rest\);/);
  assert.match(app,
    /theme: "Theme \\u2014 bare toggles; status, toggle/);
  assert.match(app,
    /"Theme status \(preference vs resolved\)",\s*"\s*\/theme status"/);
  assert.match(app, /\\u00b7 \/theme toggle/);
  assert.match(app, /"\/theme " \+ pref/);
  assert.match(html,
    /<kbd>\/theme \[status\|toggle\|system\|light\|dark\]<\/kbd>/);
  assert.match(html, /terminal panel stays/);
  assert.match(html, /immediately mid-turn/);
  assert.match(app, /scene === "theme-slash"/);
  assert.match(shots, /"details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
