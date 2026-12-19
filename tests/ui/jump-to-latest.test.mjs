/* Round 97 jump-to-latest: scrolling up to read during a turn
 * used to be overridden — setActivity force-scrolled on every
 * reasoning/tool event and every assistant message forced the
 * bottom. Now turn activity only follows when the reader is
 * already near the bottom; scrolled up, a pill over the
 * transcript announces "New activity" (plain "Latest" when
 * merely scrolled away) and one click returns. Static contract
 * checks (the Tauri shell cannot compile on the dev VM —
 * missing webkit2gtk/gtk); the DEMO scene exercises the real
 * paths in check-ui.mjs.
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
const shots = read("scripts/screenshots.mjs");

test("activity updates no longer force-scroll", () => {
  const fn = app.slice(app.indexOf("function setActivity"),
    app.indexOf("function queueModeActive"));
  assert.match(fn, /scrollMessages\(\);/);
  assert.doesNotMatch(fn, /scrollMessages\(true\)/);
});

test("only the reader's own prompt forces the bottom", () => {
  assert.match(app, /scrollMessages\(role === "user"\);/);
  /* Compaction divider arriving mid-turn does not yank either. */
  const divider = app.slice(app.indexOf("function renderCompactionDivider"),
    app.indexOf("function onCompactionEvent"));
  assert.doesNotMatch(divider, /scrollMessages\(true\)/);
});

test("scrolled-up activity sets unseenBelow, bottom clears it", () => {
  assert.match(app, /unseenBelow: false,/);
  assert.match(app, /state\.unseenBelow = true;/);
  /* Round 186: smart (default) keeps round 97 exactly;
   * always/never are opt-in, force jumps in every mode. */
  assert.match(app,
    /if \(force \|\| follow === "always" \|\|\n      \(follow === "smart" && nearBottom\(\)\)\) \{\n    el\.scrollTop = el\.scrollHeight;\n    state\.unseenBelow = false;/);
  /* Display only: no storage key in either direction. */
  assert.doesNotMatch(app, /storage(Set|Get)\("boc\.[^"]*(unseen|latest)/i);
});

test("pill shows only when scrolled away from a scrollable transcript", () => {
  assert.match(app,
    /btn\.hidden = nearBottom\(\) \|\| el\.scrollHeight <= el\.clientHeight \+ 120;/);
  assert.match(app, /btn\.classList\.toggle\("has-new", state\.unseenBelow\);/);
  assert.match(app, /t\("newActivityBelow"\) : t\("jumpLatest"\)/);
  assert.match(html, /id="messages-wrap"/);
  assert.match(html, /id="jump-latest" hidden/);
  assert.match(css, /#jump-latest\.has-new/);
  assert.match(css, /#jump-latest\[hidden\] \{ display: none; \}/);
});

test("manual scroll, resize and locale keep the pill honest", () => {
  assert.match(app, /\$\("messages"\)\.addEventListener\("scroll", updateJumpLatest\);/);
  assert.match(app, /window\.addEventListener\("resize", updateJumpLatest\);/);
  assert.match(app, /\$\("jump-latest"\)\.addEventListener\("click", jumpToLatest\);/);
  const locale = app.slice(app.indexOf("function applyLocale"),
    app.indexOf("// ---------------------------------------------------------------- onboarding"));
  assert.match(locale, /updateJumpLatest\(\);/);
});

test("jump returns to bottom and composer; palette offers it", () => {
  assert.match(app,
    /function jumpToLatest\(\) \{\n  scrollMessages\(true\);\n  \$\("composer-input"\)\.focus\(\);\n\}/);
  assert.match(app, /add\("action", "Jump to latest message"/);
  assert.match(html, /smart follow mode \(the default\) scrolling up to read is never overridden/);
});

test("labels localised EN/AR", () => {
  assert.match(i18n, /jumpLatest: "▼ Latest"/);
  assert.match(i18n, /newActivityBelow: "New activity ▼"/);
  assert.match(i18n, /jumpLatest: "▼ الأحدث"/);
  assert.match(i18n, /newActivityBelow: "نشاط جديد ▼"/);
});

test("DEMO scene stages read-at-top + activity below, labelled", () => {
  assert.match(app, /scene === "latest"/);
  assert.match(app, /\$\("messages"\)\.scrollTop = 0;\n    updateJumpLatest\(\);/);
  assert.match(app, /New activity arrived below while you were reading/);
  assert.match(app, /mock transcript, nothing ran/);
  assert.match(shots, /"details", "find", "drafts", "latest", "copy-message",\s*"prompt-nav",\s*"session-nav",\s*"pin-archive-slash",\s*"delete-slash",\s*"stop-slash",\s*"slash-strict",\s*"slash-typo",\s*"remember-slash",\s*"connect-slash",\s*"variant",\s*"language",\s*"settings-section",\s*"tasks-slash",\s*"model-slash",\s*"search-slash", "export-format", "export-sanitize-desktop", "new-title", "resume-slash",\s*"mcp-slash", "diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
