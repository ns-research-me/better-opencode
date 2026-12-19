/* Round 120 help by typing: finding a command meant
 * opening the palette first and typing in its box, because
 * /help refused every argument (round 104), so the word you
 * already know could not be typed, like /mcp before round
 * 117. Now /help [filter] opens the palette already
 * filtered (names and descriptions), bare still opens it
 * whole, and filtering runs nothing. Parser exercised for
 * real by extracting it; wiring is static contract; the
 * DEMO scene exercises the real handler in check-ui.mjs.
 * UI-only: no core/CLI/shell change (shell still
 * uncompiled on this VM — missing webkit2gtk/gtk). Run:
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

const helperSrc = app.slice(app.indexOf("function parseHelpSlash"),
  app.indexOf("/* The one way into the palette"));
const parse = new Function(helperSrc + "\nreturn parseHelpSlash;")();

test("bare opens the whole palette; a word filters verbatim", () => {
  assert.deepEqual(parse(""), { filter: null });
  assert.deepEqual(parse("   "), { filter: null });
  assert.deepEqual(parse(null), { filter: null });
  assert.deepEqual(parse("terminal"), { filter: "terminal" });
  assert.deepEqual(parse("  terminal tab "), { filter: "terminal tab" });
  /* A command name with its slash, and flags as words. */
  assert.deepEqual(parse("/terminal"), { filter: "/terminal" });
  assert.deepEqual(parse("--locked"), { filter: "--locked" });
});

test("a lone slash lists the slash commands", () => {
  assert.deepEqual(parse("/"), { filter: "/" });
  assert.deepEqual(parse(" / "), { filter: "/" });
});

test("punctuation-only filters refuse, open nothing", () => {
  for (const bad of ["!!!", "--", "///", "…"]) {
    const err = parse(bad).error;
    assert.match(err, /needs a word to filter by/);
    assert.match(err, /nothing was opened/);
    assert.match(err, /bare \/help opens the whole palette/);
  }
});

test("over-100 filters refuse unrepeated", () => {
  assert.deepEqual(parse("x".repeat(100)), { filter: "x".repeat(100) });
  const err = parse("x".repeat(101)).error;
  assert.match(err, /101 characters; keep it under 100/);
  assert.match(err, /nothing was opened/);
  assert.ok(!err.includes("xxxx"), "filter must not be echoed");
});

test("unicode words filter; length counts characters", () => {
  assert.deepEqual(parse("العربية"), { filter: "العربية" });
  assert.deepEqual(parse("é".repeat(100)), { filter: "é".repeat(100) });
  assert.match(parse("é".repeat(101)).error, /101 characters/);
});

test("slash case, palette entry and Settings docs", () => {
  assert.match(app, /case "help": \{/);
  assert.match(app, /runHelpSlash\(rest\)/);
  assert.match(app, /openPalette\(parsed\.filter\)/);
  /* Filtering runs nothing; the toast says so. */
  assert.match(app, /Nothing " \+\s*"has run yet; pick a command/);
  /* A permission prompt blocks help, named not silent. */
  assert.match(app, /Answer the permission prompt first/);
  assert.match(app, /"Find a command\\u2026", "\/help <filter>"/);
  assert.match(app, /input\.value = "\/help ";/);
  assert.match(app,
    /help: "Command palette \\u2014 status reports it \(works mid-turn, opens nothing\)/);
  assert.match(html, /<kbd>\/help \[status\|filter\]<\/kbd>/);
  assert.match(html, /names and descriptions<\/strong>/);
  assert.match(html, /Filtering <strong>runs nothing<\/strong>/);
});

test("one opener; click events never become a filter", () => {
  assert.match(app, /function openPalette\(filter\) \{/);
  assert.match(app, /if \(typeof filter !== "string"\) filter = null;/);
  assert.match(app, /\$\("palette-input"\)\.value = filter \|\| "";/);
  assert.match(app, /if \(state\.pendingPermission\) return false;/);
  /* The Commands button wraps the call (no event as filter). */
  assert.match(app,
    /\$\("open-palette"\)\.addEventListener\("click", \(\) => openPalette\(\)\);/);
  assert.doesNotMatch(app,
    /\$\("open-palette"\)\.addEventListener\("click", openPalette\);/);
});

test("palette hints carry descriptions; guard and scene", () => {
  /* Built-in palette entries show what the command does, so
   * a filter word matches descriptions, not only names. */
  assert.match(app, /add\("command", "\/" \+ name,\s*BUILTIN_SLASH_INFO\[name\] \|\| "built-in",/);
  /* /help left the round-104 guard (round 121 emptied it). */
  /* Round 121: the round-104 guard is gone entirely (/undo /redo were last). */
  assert.doesNotMatch(app, /const NO_ARG_SLASH/);
  assert.doesNotMatch(html,
    /take no argument \(<kbd>\/undo<\/kbd> <kbd>\/redo<\/kbd> <kbd>\/help<\/kbd>/);
  assert.match(app, /scene === "help-slash"/);
  assert.match(app, /runBuiltinSlash\("\/help terminal"\)/);
  assert.match(shots, /"diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
