/* Round 102 delete by typing: deleting the current session was a
 * sidebar button only, so typing /delete sent it to the model.
 * /delete now opens the same confirm-first deleteSession the
 * sidebar uses, and the guards moved into deleteSession itself:
 * the open session cannot be deleted mid-turn, a rename in
 * progress refuses, queued prompts bound to the session are
 * named in the confirm and dropped only after a successful
 * delete (cancel/failure keeps them), and the state is re-checked
 * after the confirm. Static contract checks (the Tauri shell
 * cannot compile on the dev VM — missing webkit2gtk/gtk); the DEMO
 * scene exercises the real handler in check-ui.mjs.
 * Round 170 adds /delete status (see
 * delete-status.test.mjs); bare /delete is unchanged.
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

const del = app.slice(app.indexOf("async function deleteSession(s) {"),
  app.indexOf("/* Persisted tool status"));
const slash = app.slice(app.indexOf('case "delete": {'),
  app.indexOf('case "compact":'));

test("built-in with autocomplete info; custom commands keep precedence", () => {
  assert.match(app, /"pin", "unpin", "archive", "unarchive", "delete", "stop",\s*"permissions", "tasks", "todos", "search", "sidebar", "project", "folder",\s*"worktree", "worktrees", "queue", "attach", "history", "notify", "tray",\s*"update", "updates", "setup", "wizard", "onboarding", "voice", "status", "mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\];/);
  assert.match(app, /delete: "Delete this session/);
  /* Precedence + queue refusal come from the one BUILTIN_SLASH list. */
  assert.match(app, /state\.customCommands\.some\(\(cmd\) => cmd\.name\.toLowerCase\(\) === name\)/);
  assert.match(app, /BUILTIN_SLASH\.includes\(slash\[1\]\.toLowerCase\(\)\)/);
});

test("/delete [status] via shared runner; words refuse unrepeated", () => {
  /* Round 170: status/report join bare /delete in
   * runDeleteSlash; any other word refuses in
   * parseDeleteSlash without being repeated. */
  assert.match(slash, /runDeleteSlash\(rest\)/);
  assert.match(app, /Usage: \/delete or \/delete status/);
  assert.match(app, /Another "\s*\+\s*"session is a sidebar job/);
  assert.match(app, /No session to delete yet/);
  assert.match(app, /await deleteSession\(session\);/);
  assert.doesNotMatch(slash, /invoke\(/);
});

test("confirm first, safe Cancel focused, archive offered as reversible", () => {
  assert.match(del, /confirmDialog\("Delete session\?"/);
  assert.match(app, /openModal\("confirm-modal", \$\("confirm-cancel"\)\)/);
  assert.match(del, /\/archive puts a session away reversibly instead/);
  assert.match(del, /This cannot be undone/);
  assert.match(del, /if \(!ok\) return;/);
});

test("open session refuses mid-turn/permission; rename refuses", () => {
  assert.match(del, /s\.id === state\.activeSessionId &&\s*\(state\.turnInFlight \|\| state\.sending \|\| state\.pendingPermission\)/);
  assert.match(del, /Wait for the current turn to finish before deleting/);
  assert.match(del, /state\.renamingSessionId === s\.id/);
  assert.match(del, /state\.caps\.deleteSession === false/);
});

test("state re-checked after the confirm closes", () => {
  const after = del.slice(del.indexOf("if (!ok) return;"));
  assert.match(after, /state\.sessions\.some\(\(x\) => x\.id === s\.id\)/);
  assert.match(after, /A turn started in this session/);
  assert.ok(after.indexOf("A turn started") <
    after.indexOf('invoke("delete_session"'));
});

test("queued prompts named in confirm, dropped only on success", () => {
  assert.match(del, /const queued = state\.promptQueue\.filter\(/);
  assert.match(del, /queued prompt/);
  assert.match(del, /will also be dropped/);
  const afterInvoke = del.slice(del.indexOf('invoke("delete_session"'));
  assert.match(afterInvoke, /const droppedQueued = state\.promptQueue\.filter\(/);
  assert.match(afterInvoke, /state\.promptQueue = state\.promptQueue\.filter\(/);
  assert.match(afterInvoke, /dropped with it/);
  /* The drop is after the success path, never before the confirm. */
  assert.ok(del.indexOf("droppedQueued") > del.indexOf("if (!ok) return;"));
});

test("worktree stays on disk; draft dropped with the session", () => {
  assert.match(del, /worktree checkout and branch/);
  assert.match(del, /stay on disk/);
  assert.match(del, /state\.composerDrafts\.delete\(s\.id\)/);
});

test("palette label localised EN/AR; Settings + DEMO scene document it", () => {
  assert.match(app, /add\("action", t\("deleteCurrentSession"\), "\/delete",\s*\(\) => runBuiltinSlash\("\/delete"\)\)/);
  assert.match(i18n, /deleteCurrentSession: "Delete current session/);
  assert.match(i18n, /deleteCurrentSession: "حذف الجلسة الحالية/);
  assert.match(html, /<kbd>\/delete<\/kbd>/);
  assert.match(html, /\/pin \/unpin \/archive \/unarchive \/delete \/stop \/permissions \/tasks \/todos \/search \/sidebar \/project \/folder \/worktree \/worktrees \/queue \/attach \/history \/notify \/tray \/update \/updates \/setup \/wizard \/onboarding \/voice \/status \/mode \/context \/drafts \/jump \/archived \/pinned\)/);
  assert.match(app, /scene === "delete-slash"/);
  assert.match(shots, /"pin-archive-slash",\s*"delete-slash",\s*"stop-slash",\s*"slash-strict",\s*"slash-typo",\s*"remember-slash",\s*"connect-slash",\s*"variant",\s*"language",\s*"settings-section",\s*"tasks-slash",\s*"model-slash",\s*"search-slash", "export-format", "export-sanitize-desktop", "new-title", "resume-slash",\s*"mcp-slash", "diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
