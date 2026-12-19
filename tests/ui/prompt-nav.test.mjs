/* Round 99 prompt navigation: find locates text and jump-to-latest
 * locates the bottom, but stepping between your own turns in a long
 * transcript meant scrollbar hunting. Alt+Up / Alt+Down (and the
 * palette) now walk prompt by prompt from the current scroll
 * position, outline the landed prompt, announce its position, and
 * say so at either end instead of wrapping. Static contract checks
 * (the Tauri shell cannot compile on the dev VM — missing
 * webkit2gtk/gtk); the DEMO scene exercises the real jump path in
 * check-ui.mjs. Run: node --test "tests/ui/*.test.mjs" */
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
const shots = read("scripts/screenshots.mjs");

const fn = app.slice(app.indexOf("function jumpToPrompt"),
  app.indexOf("/* Image attachments."));

test("only user prompts are targets, judged from the scroll top", () => {
  assert.match(fn, /querySelectorAll\("\.msg\.user"\)/);
  assert.match(fn, /topOf\(prompts\[i\]\) < top - 8/);
  assert.match(fn, /prompts\.findIndex\(\(p\) => topOf\(p\) > top \+ 8\)/);
  /* Rect-based, so container padding/positioning cannot skew it. */
  assert.match(fn, /getBoundingClientRect\(\)\.top - elTop \+ el\.scrollTop/);
});

test("ends say so instead of wrapping; empty session says so too", () => {
  assert.match(fn, /if \(!prompts\.length\) \{ toast\(t\("noPromptsYet"\)\); return false; \}/);
  assert.match(fn, /toast\(t\(dir < 0 \? "noEarlierPrompt" : "noLaterPrompt"\)\);/);
  assert.doesNotMatch(fn, /idx = dir < 0 \? prompts\.length - 1 : 0/);
});

test("landed prompt is outlined exactly once and scrolled to", () => {
  assert.match(fn, /prompts\.forEach\(\(p\) => p\.classList\.remove\("prompt-target"\)\);/);
  assert.match(fn, /target\.classList\.add\("prompt-target"\);/);
  /* Round 138: the landing tail is landOnPrompt, shared
   * with /jump first/last/prompt <n> (same rect math). */
  assert.match(fn, /return landOnPrompt\(prompts, idx\);/);
  assert.match(fn, /target\.getBoundingClientRect\(\)\.top - elTop \+ el\.scrollTop - 8/);
  assert.match(css, /\.msg\.prompt-target \.body \{ outline: 2px solid var\(--accent\);/);
});

test("position is announced and the Latest pill stays honest", () => {
  assert.match(fn, /announce\(t\("promptPosition", \{ n: idx \+ 1, total: prompts\.length \}\)\);/);
  assert.match(fn, /updateJumpLatest\(\);/);
  /* Display only: no storage, no focus theft from the composer. */
  assert.doesNotMatch(fn, /storageSet|localStorage|\.focus\(\)/);
});

test("Alt+arrows only — plain arrows keep prompt history, modals excluded", () => {
  assert.match(app, /e\.altKey && !mod && !e\.shiftKey &&\s*\(e\.key === "ArrowUp" \|\| e\.key === "ArrowDown"\) &&\s*!state\.pendingPermission && !modalStack\.length/);
  assert.match(app, /jumpToPrompt\(e\.key === "ArrowUp" \? -1 : 1\);/);
});

test("palette offers both directions with the chord as hint", () => {
  assert.match(app, /add\("action", t\("prevPrompt"\), "Alt\+\\u2191 \\u00b7 \/jump prev", \(\) => jumpToPrompt\(-1\)\);/);
  assert.match(app, /add\("action", t\("nextPrompt"\), "Alt\+\\u2193 \\u00b7 \/jump next", \(\) => jumpToPrompt\(1\)\);/);
});

test("labels localised EN/AR with position template", () => {
  assert.match(i18n, /prevPrompt: "Previous prompt"/);
  assert.match(i18n, /promptPosition: "Prompt \{n\} of \{total\}"/);
  assert.match(i18n, /noEarlierPrompt: "No earlier prompt in this session\."/);
  assert.match(i18n, /prevPrompt: "الطلب السابق"/);
  assert.match(i18n, /promptPosition: "الطلب \{n\} من \{total\}"/);
  assert.match(i18n, /noLaterPrompt: "لا يوجد طلب أحدث في هذه الجلسة\."/);
});

test("Settings documents it; DEMO scene stages prompt 4 of 6", () => {
  assert.match(html, /<kbd>Alt\+↑ \/ Alt\+↓<\/kbd> <span>Step to the previous \/ next prompt/);
  assert.match(app, /scene === "prompt-nav"/);
  assert.match(app, /step between prompts/);
  assert.match(shots, /"copy-message",\s*"prompt-nav",\s*"session-nav",\s*"pin-archive-slash",\s*"delete-slash",\s*"stop-slash",\s*"slash-strict",\s*"slash-typo",\s*"remember-slash",\s*"connect-slash",\s*"variant",\s*"language",\s*"settings-section",\s*"tasks-slash",\s*"model-slash",\s*"search-slash", "export-format", "export-sanitize-desktop", "new-title", "resume-slash",\s*"mcp-slash", "diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
