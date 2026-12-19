/* Round 95 find-in-session: Ctrl+F / /find [text] highlights
 * literal, case-insensitive matches in the open transcript and
 * steps through them (the sidebar search finds which session;
 * this finds where in it). Display only, query never stored.
 * Static contract checks (the Tauri shell cannot compile on
 * the dev VM — missing webkit2gtk/gtk); the DEMO scene
 * exercises the real handler in check-ui.mjs.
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
const css = read("ui/styles.css");
const i18n = read("ui/i18n.js");

test("/find is a built-in with a description, custom wins", () => {
  assert.match(app, /"thinking", "details", "find", "remember", "connect",\s*"variant", "effort", "language", "lang",\s*"pin", "unpin", "archive", "unarchive", "delete", "stop",\s*"permissions", "tasks", "todos", "search", "sidebar", "project", "folder",\s*"worktree", "worktrees", "queue", "attach", "history", "notify", "tray",\s*"update", "updates", "setup", "wizard", "onboarding", "voice", "status", "mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /find: "Find in this session/);
  assert.match(app, /case "find":/);
  /* The argument is the search text verbatim, spaces kept. */
  assert.match(app, /runFindSlash\(rest\);/);
  assert.match(html, /\/find/);
  assert.match(html, /Ctrl\+F/);
});

test("Ctrl+F finds here, Ctrl+Shift+F still searches every session", () => {
  assert.match(app, /if \(k === "f" && e\.shiftKey\)/);
  assert.match(app, /if \(k === "f" && !e\.shiftKey\)/);
  assert.match(app, /openFind\(null\)/);
  /* Palette offers the same handler. */
  assert.match(app, /"Find in this session", "Ctrl\+F · \/find"/);
});

test("search is literal and case-insensitive, chrome skipped", () => {
  assert.match(app, /const needle = query\.toLowerCase\(\)/);
  assert.match(app, /hay\.indexOf\(needle, pos\)/);
  assert.doesNotMatch(app, /new RegExp\(query/);
  assert.match(app, /closest\("button, summary, \.msg-head, "/);
  assert.match(app, /\.code-head, \.code-gutter, \.tool-section-label/);
  /* Reasoning hidden by /thinking cannot hold a shown hit. */
  assert.match(app, /!state\.showThinking && el\.closest\("\.thinking-block"\)/);
});

test("highlights are removable marks, capped and counted honestly", () => {
  assert.match(app, /const FIND_MAX_HITS = 500/);
  assert.match(app, /mark\.className = "find-hit"/);
  assert.match(app, /state\.find\.truncated = true/);
  assert.match(app, /First " \+ FIND_MAX_HITS \+ " matches highlighted/);
  assert.match(app, /function clearFindHighlights\(\)/);
  assert.match(app, /mark\.replaceWith\(document\.createTextNode\(mark\.textContent\)\)/);
  assert.match(css, /mark\.find-hit\.current/);
  assert.match(app, /t\("findNoMatches"\)/);
  assert.match(i18n, /findNoMatches: "No matches"/);
  assert.match(i18n, /findCount: "\{n\} of \{total\}"/);
});

test("stepping wraps, opens collapsed sections, survives re-render", () => {
  assert.match(app, /\(find\.idx \+ dir \+ find\.hits\.length\) % find\.hits\.length/);
  assert.match(app, /const details = current\.closest\("details"\)/);
  assert.match(app, /if \(details\) details\.open = true/);
  assert.match(app, /if \(card\) setToolCardOpen\(card, true\)/);
  assert.match(app, /scrollIntoView\(\{ block: "center" \}\)/);
  /* A re-render dropping highlighted nodes re-runs the search. */
  assert.match(app, /find\.hits\.some\(\(mark\) => !mark\.isConnected\)/);
  /* Enter / Shift+Enter / F3 step; Esc closes. */
  assert.match(app, /stepFind\(e\.shiftKey \? -1 : 1\)/);
  assert.match(app, /e\.key === "F3"/);
});

test("closing clears highlights; switching sessions closes find", () => {
  assert.match(app, /function closeFind\(refocus\)/);
  assert.match(app, /async function selectSession\(id\) \{\n  closeFind\(false\)/);
  /* Esc hierarchy: dialog, then find, then diff/terminal/stop. */
  const esc = app.slice(app.indexOf('if (e.key === "Escape") {\n      // Permission'));
  assert.ok(esc.indexOf('closeFind(true)') < esc.indexOf('setDiffOpen(false)'));
  assert.ok(esc.indexOf('setDiffOpen(false)') < esc.indexOf('stopTurn()'));
  /* The query is never persisted. */
  assert.doesNotMatch(app, /storageSet\("boc\.find/);
});

test("bar markup is labelled and localised", () => {
  assert.match(html, /id="find-bar" hidden role="search"/);
  assert.match(html, /id="find-input" type="search"/);
  assert.match(html, /id="find-count" class="muted small" role="status"/);
  assert.match(html, /data-i18n-attr="placeholder:findInSessionPh/);
  assert.match(i18n, /findInSessionPh: "Find in this session…"/);
  assert.match(i18n, /findInSessionPh: "بحث في هذه الجلسة…"/);
});

test("DEMO scene runs the real handler, labelled", () => {
  assert.match(app, /scene === "find"/);
  assert.match(app, /runBuiltinSlash\("\/find trailing"\)/);
  assert.match(app, /DEMO \\u2014 mock transcript/);
  const shots = read("scripts/screenshots.mjs");
  assert.match(shots, /"details", "find", "drafts", "latest", "copy-message",\s*"prompt-nav",\s*"session-nav",\s*"pin-archive-slash",\s*"delete-slash",\s*"stop-slash",\s*"slash-strict",\s*"slash-typo",\s*"remember-slash",\s*"connect-slash",\s*"variant",\s*"language",\s*"settings-section",\s*"tasks-slash",\s*"model-slash",\s*"search-slash", "export-format", "export-sanitize-desktop", "new-title", "resume-slash",\s*"mcp-slash", "diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
