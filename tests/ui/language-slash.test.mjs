/* Round 109 language by typing: switching the interface
 * language meant Settings, the palette toggle or wizard
 * step 1 — typing /language went to the model as a prompt,
 * like /theme before round 93. Now /language [en|ar]
 * (alias /lang) runs the same applyLocale as the Settings
 * buttons: no argument reports (never toggles), aliases
 * include the Arabic name itself, rtl/ltr refuse (direction
 * follows the language), and any other language refuses
 * honestly — only English and Arabic exist, chrome only.
 * Parser exercised for real by extracting it; wiring is
 * static contract; the DEMO scene exercises the real
 * handler in check-ui.mjs. UI-only: no core/CLI/shell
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
const i18n = read("ui/i18n.js");
const shots = read("scripts/screenshots.mjs");

const helperSrc = app.slice(app.indexOf("const LANGUAGE_ALIASES"),
  app.indexOf("// ---------------------------------------------------------------- state + dom"));
const { parse } = new Function(
  helperSrc + "\nreturn { parse: parseLanguageSlash };")();

test("en/ar and their names parse, case/space-insensitive", () => {
  for (const arg of ["en", "english", " EN ", "English"]) {
    assert.deepEqual(parse(arg), { locale: "en" });
  }
  for (const arg of ["ar", "arabic", " AR ", "Arabic", "العربية"]) {
    assert.deepEqual(parse(arg), { locale: "ar" });
  }
});

test("no argument reports — it never toggles", () => {
  assert.deepEqual(parse(""), { report: true });
  assert.deepEqual(parse("   "), { report: true });
  assert.deepEqual(parse(null), { report: true });
  assert.match(app, /No argument reports \(it does not toggle/);
});

test("rtl/ltr refuse: direction follows the language", () => {
  for (const arg of ["rtl", "ltr", "RTL"]) {
    const err = parse(arg).error;
    assert.match(err, /is a direction, not a language/);
    assert.match(err, /\/language ar for Arabic \(right-to-left\)/);
    assert.match(err, /Nothing was changed/);
  }
});

test("other languages refuse honestly: only en/ar exist", () => {
  for (const arg of ["fr", "french", "es", "de", "en ar", "--ar"]) {
    const err = parse(arg).error;
    assert.match(err, /Usage: \/language \[status\|en\|ar\]/);
    assert.match(err, /English and العربية \(Arabic\) only/);
    assert.match(err, /no other language is promised/);
    assert.match(err, /Nothing was changed/);
  }
  /* The parser cannot drift from the shipped locales. */
  assert.match(i18n, /const LOCALES = \["en", "ar"\];/);
  assert.match(i18n, /const RTL_LOCALES = \["ar"\];/);
});

test("built-ins, autocomplete info and palette are wired", () => {
  assert.match(app, /"variant", "effort", "language", "lang",/);
  assert.match(app, /language: "Interface language/);
  assert.match(app, /lang: "Interface language/);
  assert.match(app, /"Language: English"/);
  assert.match(app, /current \\u00b7 \/language en/);
  assert.match(app, /runBuiltinSlash\("\/language ar"\)/);
  /* Custom-command precedence + queue refusal come from the
   * one BUILTIN_SLASH list, as for every built-in. */
  assert.match(app, /BUILTIN_SLASH\.includes\(slash\[1\]\.toLowerCase\(\)\)/);
});

test("handler reuses applyLocale; report states chrome-only scope", () => {
  assert.match(app, /case "language": case "lang": \{/);
  assert.match(app, /applyLocale\(parsed\.locale, true\)/);
  assert.match(app, /runLanguageSlash\(rest\);/);
  assert.match(app, /chrome only; replies, tool output, session /);
  assert.match(app, /the only two and no other language is promised/);
  assert.match(app, /Interface language is already/);
  /* applyLocale is the Settings path: persisted, lang/dir flip. */
  assert.match(app, /storageSet\("boc\.locale", state\.locale\)/);
  assert.match(app, /document\.documentElement\.dir =/);
});

test("Settings documents it in shortcuts and autocomplete list", () => {
  assert.match(html, /<kbd>\/language \[status\|en\|ar\]<\/kbd>/);
  assert.match(html, /alias <kbd>\/lang<\/kbd>/);
  assert.match(html, /\/variant \/effort \/language \/lang \/pin/);
  assert.match(html, /Chrome only: replies, tool output/);
  assert.match(html, /data-locale-pref="ar"/);
});

test("DEMO scene is registered and runs the real handler", () => {
  assert.match(app, /scene === "language"/);
  assert.match(app, /runBuiltinSlash\("\/language fr"\)/);
  assert.match(app, /document\.documentElement\.dir === "rtl"/);
  assert.match(app, /content, not /);
  assert.match(shots, /"connect-slash",\s*"variant",\s*"language",\s*"settings-section",\s*"tasks-slash",\s*"model-slash",\s*"search-slash", "export-format", "export-sanitize-desktop", "new-title", "resume-slash",\s*"mcp-slash", "diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
