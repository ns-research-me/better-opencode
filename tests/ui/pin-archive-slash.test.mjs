/* Round 101 pin/archive slash actions: organising the current
 * session was sidebar buttons only, so typing /pin sent it to the
 * model. /pin /unpin /archive /unarchive now apply to the current
 * session through explicit set forms (never the toggle — /pin
 * twice must not unpin), refuse arguments/no-session/rename, and
 * /archive refuses mid-turn because it switches sessions. Palette
 * labels follow state. Static contract checks (the Tauri shell
 * cannot compile on the dev VM — missing webkit2gtk/gtk); the DEMO
 * scene exercises the real handler in check-ui.mjs.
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

/* Round 171: the grammar/guards moved into the shared
 * runner; the dispatch case just calls it. */
const fn = app.slice(app.indexOf("function parseOrganiseSlash"),
  app.indexOf("function renameForm(s) {"));

test("built-ins with autocomplete info; custom commands keep precedence", () => {
  assert.match(app, /"pin", "unpin", "archive", "unarchive", "delete", "stop",\s*"permissions", "tasks", "todos", "search", "sidebar", "project", "folder",\s*"worktree", "worktrees", "queue", "attach", "history", "notify", "tray",\s*"update", "updates", "setup", "wizard", "onboarding", "voice", "status", "mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\];/);
  assert.match(app, /pin: "Pin this session to the top \(unarchives it\)/);
  assert.match(app, /archive: "Archive this session \(nothing is deleted\)/);
  /* Precedence + queue refusal come from the one BUILTIN_SLASH list. */
  assert.match(app, /state\.customCommands\.some\(\(cmd\) => cmd\.name\.toLowerCase\(\) === name\)/);
  assert.match(app, /BUILTIN_SLASH\.includes\(slash\[1\]\.toLowerCase\(\)\)/);
});

test("explicit set, never toggle; sidebar buttons toggle through the set forms", () => {
  assert.match(fn, /await setPinSession\(session, name === "pin"\)/);
  assert.match(fn, /await setArchiveSession\(session, name === "archive"\)/);
  assert.doesNotMatch(fn, /togglePinSession|toggleArchiveSession/);
  assert.match(app, /async function setPinSession\(s, pinned\)/);
  assert.match(app, /function togglePinSession\(s\) \{ return setPinSession\(s, !s\.pinned\); \}/);
  assert.match(app, /async function setArchiveSession\(s, archived\)/);
  assert.match(app, /function toggleArchiveSession\(s\) \{ return setArchiveSession\(s, !s\.archived\); \}/);
});

test("already in that state says so and calls nothing", () => {
  assert.match(fn, /name === "pin" && session\.pinned/);
  assert.match(fn, /already pinned/);
  assert.match(fn, /name === "unpin" && !session\.pinned/);
  assert.match(fn, /name === "archive" && session\.archived/);
  assert.match(fn, /already archived/);
  assert.match(fn, /name === "unarchive" && !session\.archived/);
});

test("arguments, no session and an open rename are refused by name", () => {
  /* Round 171: status/report are the only argument;
   * any other word refuses unrepeated. */
  assert.match(fn, /parseOrganiseSlash\(name, rest\)/);
  assert.match(fn, /Another " \+\s*"session is a sidebar job; nothing was changed/);
  assert.match(fn, /No session to " \+ name \+ " yet/);
  assert.match(fn, /state\.renamingSessionId/);
  assert.match(fn, /Finish or cancel the sidebar rename first/);
});

test("/archive refuses mid-turn (it switches); pin/unarchive do not", () => {
  assert.match(fn, /name === "archive" &&\s*\(running \|\| state\.pendingPermission\)/);
  assert.match(fn, /archiving the open session switches to the next active one/);
  assert.doesNotMatch(fn, /name === "pin" && \(busy/);
});

test("never both: pinning unarchives, archiving unpins, DTO authoritative", () => {
  assert.match(app, /if \(updated\) Object\.assign\(s, updated\); else \{ s\.pinned = pinned; if \(pinned\) s\.archived = false; \}/);
  assert.match(app, /else \{ s\.archived = archived; if \(archived\) s\.pinned = false; \}/);
});

test("palette labels follow state and reuse the slash handler", () => {
  assert.match(app, /t\(current\.pinned \? "unpinCurrentSession" : "pinCurrentSession"\)/);
  assert.match(app, /t\(current\.archived \? "unarchiveCurrentSession" : "archiveCurrentSession"\)/);
  assert.match(app, /runBuiltinSlash\(current\.pinned \? "\/unpin" : "\/pin"\)/);
  assert.match(app, /runBuiltinSlash\(current\.archived \? "\/unarchive" : "\/archive"\)/);
});

test("labels localised EN/AR; Settings + DEMO scene document it", () => {
  assert.match(i18n, /pinCurrentSession: "Pin current session"/);
  assert.match(i18n, /archiveCurrentSession: "Archive current session"/);
  assert.match(i18n, /pinCurrentSession: "تثبيت الجلسة الحالية"/);
  assert.match(i18n, /archiveCurrentSession: "أرشفة الجلسة الحالية"/);
  assert.match(html, /<kbd>\/pin · \/archive<\/kbd>/);
  assert.match(html, /\/pin \/unpin \/archive \/unarchive \/delete \/stop \/permissions \/tasks \/todos \/search \/sidebar \/project \/folder \/worktree \/worktrees \/queue \/attach \/history \/notify \/tray \/update \/updates \/setup \/wizard \/onboarding \/voice \/status \/mode \/context \/drafts \/jump \/archived \/pinned\)/);
  assert.match(app, /scene === "pin-archive-slash"/);
  assert.match(shots, /"session-nav",\s*"pin-archive-slash",\s*"delete-slash",\s*"stop-slash",\s*"slash-strict",\s*"slash-typo",\s*"remember-slash",\s*"connect-slash",\s*"variant",\s*"language",\s*"settings-section",\s*"tasks-slash",\s*"model-slash",\s*"search-slash", "export-format", "export-sanitize-desktop", "new-title", "resume-slash",\s*"mcp-slash", "diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
