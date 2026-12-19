/* Round 89 slash-command autocomplete: typing / at the start of
 * the composer lists built-ins and Markdown custom/plugin
 * commands together, filtered as you type. Picking fills the
 * composer — it never runs the command. Static contract checks
 * (the Tauri shell cannot compile on the dev VM — missing
 * webkit2gtk/gtk); the DEMO scene exercises the real menu in
 * scripts/check-ui.mjs.
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const html = read("ui/index.html");
const app = read("ui/app.js");
const i18n = read("ui/i18n.js");
const css = read("ui/styles.css");

test("menu lists built-ins and customs together; custom wins a clash", () => {
  assert.match(html, /id="slash-menu" role="listbox"/);
  assert.match(i18n, /slashLabel: "Commands"/);
  assert.match(i18n, /slashLabel: "الأوامر"/);
  assert.match(css, /#mention-menu, #slash-menu/);
  assert.match(app, /function slashCommandItems/);
  /* Built-ins come from the one BUILTIN_SLASH list, customs from
   * the backend list; a custom name hides the built-in twin. */
  assert.match(app, /for \(const name of BUILTIN_SLASH\)/);
  assert.match(app, /if \(customNames\.has\(name\)\) continue/);
  assert.match(app, /for \(const cmd of state\.customCommands\)/);
  /* Description, argument hint, mode and source are shown. */
  assert.match(app, /BUILTIN_SLASH_INFO/);
  assert.match(app, /item\.argumentHint/);
  assert.match(app, /item\.source/);
  /* Prefix matches rank before substring matches (name only). */
  assert.match(app, /name\.startsWith\(q\)/);
});

test("only a leading slash opens it; // and mid-prompt slashes do not", () => {
  assert.match(app, /function slashTokenAtCursor/);
  /* Anchored at the composer start; the query charset excludes
   * a second slash, so // stays the literal-prompt escape. */
  assert.match(app, /\^\(\\s\*\)\\\/\(\[A-Za-z0-9_:\-\]\*\)\$/);
  /* Custom commands refresh when the menu opens. */
  assert.match(app, /refreshCustomCommands\(\)\.then/);
  /* No match says so and names the // escape. */
  assert.match(app, /No command matches/);
});

test("picking fills, never runs; keys win over history and send", () => {
  assert.match(app, /function pickSlashCommand/);
  assert.match(app, /Fill only — never run/);
  /* Pick inserts "/name " and keeps already-typed arguments. */
  assert.match(app, /const inserted = "\/" \+ item\.name \+ " "/);
  const keydown = app.slice(app.indexOf('$("composer-input").addEventListener("keydown"'));
  /* Slash arrows/Enter/Tab are handled before prompt-history
   * recall and before Enter-to-send. */
  assert.ok(keydown.indexOf("moveSlashSelection") <
    keydown.indexOf("recallPromptHistory"));
  assert.ok(keydown.indexOf("pickSlashCommand") <
    keydown.indexOf('requestSubmit'));
  /* Shift+Tab still toggles Plan/Build. */
  assert.match(keydown, /e\.key === "Tab" && !e\.shiftKey/);
  /* Esc closes the menu; submit and blur close it too. */
  assert.match(keydown, /closeSlashMenu\(\)/);
  assert.match(app, /recordPromptHistory\(text\);\n    closeMentionMenu\(\);\n    closeSlashMenu\(\);/);
  /* DEMO scene + Settings documentation. */
  assert.match(app, /scene === "slash"/);
  assert.match(app, /DEMO \\u2014 mock commands, nothing ran/);
  assert.match(html, /Type \/ at the start of the composer to autocomplete/);
  assert.match(html, /never runs it/);
});
