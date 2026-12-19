/* Round 100 session cycling: switching sessions was mouse, search
 * or palette typing only. Ctrl/Cmd+Alt+Up/Down (and the palette)
 * now step through the visible sidebar order, wrapping at the
 * ends, through the same selectSession a click uses — so drafts
 * swap, hidden archived sessions are skipped, and mid-turn/modal/
 * rename states refuse. Static contract checks (the Tauri shell
 * cannot compile on the dev VM — missing webkit2gtk/gtk); the DEMO
 * scene exercises the real cycle path in check-ui.mjs.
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

const fn = app.slice(app.indexOf("function cycleSession"),
  app.indexOf("async function newSession"));

test("walks exactly the visible sidebar list, shared with renderSessions", () => {
  assert.match(app, /function visibleSessions\(\) \{\s*sortSessions\(\);\s*return state\.sessions\.filter\(\(s\) =>\s*!\(s\.archived && !state\.showArchived && s\.id !== state\.activeSessionId\)\);/);
  assert.match(app, /for \(const s of visibleSessions\(\)\) \{/);
  assert.match(fn, /const list = visibleSessions\(\);/);
});

test("wraps at either end; no/only-one session says so", () => {
  assert.match(fn, /\(cur \+ dir \+ list\.length\) % list\.length/);
  assert.match(fn, /cur < 0\s*\? \(dir < 0 \? list\.length - 1 : 0\)/);
  assert.match(fn, /if \(!list\.length\) \{ toast\(t\("noSessionsYet"\)\); return false; \}/);
  assert.match(fn, /if \(list\.length === 1\) \{ toast\(t\("onlyOneSession"\)\); return false; \}/);
});

test("switches through selectSession so drafts swap with it", () => {
  assert.match(fn, /await selectSession\(target\.id\);/);
  /* No parallel switch path that could skip the draft swap. */
  assert.doesNotMatch(fn, /state\.activeSessionId =|stashComposerDraft|restoreComposerDraft/);
});

test("refused mid-turn, over a permission prompt, or mid-rename", () => {
  assert.match(fn, /state\.turnInFlight \|\| state\.sending \|\| state\.pendingPermission/);
  assert.match(fn, /Wait for the current turn to finish before switching sessions\./);
  assert.match(fn, /if \(state\.renamingSessionId\) \{/);
});

test("rapid presses queue and judge from where the last landed", () => {
  assert.match(fn, /state\.sessionCycleChain = \(state\.sessionCycleChain \|\| Promise\.resolve\(\)\)\s*\.then\(step, step\);/);
  assert.match(fn, /const cur = list\.findIndex\(\(x\) => x\.id === state\.activeSessionId\);/);
});

test("landed session announced with position; focus to composer", () => {
  assert.match(fn, /announce\(t\("sessionPosition", \{\s*title: target\.title \|\| "Untitled session",\s*n: idx \+ 1, total: list\.length,\s*\}\)\);/);
  assert.match(fn, /\$\("composer-input"\)\.focus\(\);/);
  assert.doesNotMatch(fn, /storageSet|localStorage/);
});

test("Ctrl/Cmd+Alt+arrows only — Alt alone keeps prompt nav, modals excluded", () => {
  assert.match(app, /mod && e\.altKey && !e\.shiftKey &&\s*\(e\.key === "ArrowUp" \|\| e\.key === "ArrowDown"\) &&\s*!state\.pendingPermission && !modalStack\.length/);
  assert.match(app, /cycleSession\(e\.key === "ArrowUp" \? -1 : 1\)/);
  assert.match(app, /add\("action", t\("prevSession"\), "Ctrl\+Alt\+\\u2191", \(\) => cycleSession\(-1\)\);/);
  assert.match(app, /add\("action", t\("nextSession"\), "Ctrl\+Alt\+\\u2193", \(\) => cycleSession\(1\)\);/);
});

test("labels localised EN/AR; Settings + DEMO scene document it", () => {
  assert.match(i18n, /prevSession: "Previous session"/);
  assert.match(i18n, /sessionPosition: "\{title\} — session \{n\} of \{total\}"/);
  assert.match(i18n, /prevSession: "الجلسة السابقة"/);
  assert.match(i18n, /sessionPosition: "\{title\} — الجلسة \{n\} من \{total\}"/);
  assert.match(html, /<kbd>Ctrl\+Alt\+↑ \/ Ctrl\+Alt\+↓<\/kbd> <span>Step to the previous \/ next session/);
  assert.match(app, /scene === "session-nav"/);
  assert.match(shots, /"prompt-nav",\s*"session-nav",\s*"pin-archive-slash",\s*"delete-slash",\s*"stop-slash",\s*"slash-strict",\s*"slash-typo",\s*"remember-slash",\s*"connect-slash",\s*"variant",\s*"language",\s*"settings-section",\s*"tasks-slash",\s*"model-slash",\s*"search-slash", "export-format", "export-sanitize-desktop", "new-title", "resume-slash",\s*"mcp-slash", "diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
