/* Round 94 tool details: /details expands/collapses every tool
 * card's Arguments/Output at once (the familiar tool-details
 * toggle) instead of clicking each card. Persisted display
 * preference (boc.showToolDetails, default collapsed); new cards
 * render in that state, a result update keeps the card's own
 * state, and a manual click overrides just that card.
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

test("/details is a built-in with a description, custom wins", () => {
  assert.match(app, /"thinking", "details", "find", "remember", "connect",\s*"variant", "effort", "language", "lang",\s*"pin", "unpin", "archive", "unarchive", "delete", "stop",\s*"permissions", "tasks", "todos", "search", "sidebar", "project", "folder",\s*"worktree", "worktrees", "queue", "attach", "history", "notify", "tray",\s*"update", "updates", "setup", "wizard", "onboarding", "voice", "status", "mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /details: "Tool cards/);
  /* One list feeds autocomplete, palette and queue refusal;
   * the custom-command precedence is the shared path. */
  assert.match(app, /customCommands\.some\(\(cmd\) => cmd\.name\.toLowerCase\(\) === name\)/);
  assert.match(html, /\/details/);
  assert.match(html, /Expand or collapse every tool card/);
});

test("preference defaults collapsed and persists", () => {
  assert.match(app, /showToolDetails: storageGet\("boc\.showToolDetails"\) === "1"/);
  assert.match(app, /if \(!DEMO\) \{\s*\n\s*storageSet\("boc\.showToolDetails", open \? "1" : "0"\);/);
});

test("new cards render expanded only when the preference is on", () => {
  assert.match(app, /const expanded = hasDetail && state\.showToolDetails/);
  assert.match(app, /aria-expanded="' \+ String\(expanded\)/);
  assert.match(app, /'<div class="tool-body"' \+ \(expanded \? "" : " hidden"\)/);
});

test("one helper keeps body, class, aria and title in sync", () => {
  assert.match(app, /function setToolCardOpen\(card, open\)/);
  assert.match(app, /bodyEl\.hidden = !open/);
  assert.match(app, /card\.classList\.toggle\("open", open\)/);
  assert.match(app, /head\.setAttribute\("aria-expanded", String\(open\)\)/);
  /* Cards with nothing to expand are left alone, not counted. */
  assert.match(app, /if \(!bodyEl\) return false/);
  /* The per-card click goes through the same helper. */
  assert.match(app, /setToolCardOpen\(card, !card\.classList\.contains\("open"\)\)/);
});

test("a result update keeps the card's own open state", () => {
  assert.match(app, /const wasOpen = card\.classList\.contains\("open"\)/);
  assert.match(app, /setToolCardOpen\(fresh, wasOpen\)/);
});

test("/details toggles, show/hide/status explicit, junk refused unrepeated", () => {
  /* Round 146 grammar lives in parseDetailsSlash/
   * runDetailsSlash (details-slash.test.mjs exercises it);
   * the round-94 "already shown/hidden" short-circuit and
   * the echoed refusal are gone. */
  assert.match(app, /case "details":/);
  assert.match(app, /runDetailsSlash\(rest\);/);
  assert.match(app, /\["show", "on", "expand", "open"\]\.includes\(arg\)/);
  assert.match(app, /\["hide", "off", "collapse", "close"\]\.includes\(arg\)/);
  assert.ok(!app.includes("Tool details are already shown"));
  assert.ok(!app.includes("/details takes on or off"));
  assert.match(app, /function setToolDetails\(open\)/);
  assert.match(app, /querySelectorAll\("\.tool-card"\)/);
  assert.match(app, /new tool calls start expanded/);
  assert.match(app, /new tool calls start collapsed/);
});

test("palette and DEMO scene offer it, labelled", () => {
  assert.match(app, /"Show tool details \(expand tool cards\)",/);
  assert.match(app, /"Hide tool details \(collapse tool cards\)"/);
  assert.match(app, /scene === "details"/);
  assert.match(app, /runBuiltinSlash\("\/details"\)/);
  assert.match(app, /DEMO \\u2014 mock tool/);
  const shots = read("scripts/screenshots.mjs");
  assert.match(shots, /"details", "find", "drafts", "latest", "copy-message",\s*"prompt-nav",\s*"session-nav",\s*"pin-archive-slash",\s*"delete-slash",\s*"stop-slash",\s*"slash-strict",\s*"slash-typo",\s*"remember-slash",\s*"connect-slash",\s*"variant",\s*"language",\s*"settings-section",\s*"tasks-slash",\s*"model-slash",\s*"search-slash", "export-format", "export-sanitize-desktop", "new-title", "resume-slash",\s*"mcp-slash", "diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
