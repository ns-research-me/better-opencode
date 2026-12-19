/* Round 98 per-message Copy: /copy only reached the last reply,
 * so copying an earlier reply meant selecting rendered text and
 * losing the Markdown, and prompts had no copy at all. Now every
 * message with text carries Copy on hover/keyboard focus — reply
 * as raw Markdown (reasoning excluded), prompt exactly as typed
 * (images excluded); empty/streaming/reasoning-only bubbles offer
 * none until text finalizes. Static contract checks (the Tauri
 * shell cannot compile on the dev VM — missing webkit2gtk/gtk);
 * the DEMO scene exercises the real render paths in check-ui.mjs.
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

test("every rendered message keeps its exact source and a Copy button", () => {
  assert.match(app, /wrap\.dataset\.content = content \|\| "";/);
  assert.match(app, /actions\.appendChild\(messageCopyButton\(wrap, role\)\);/);
  assert.match(app, /btn\.className = "msg-act msg-copy-btn";/);
});

test("copy reads dataset.content, never the rendered body or reasoning", () => {
  const fn = app.slice(app.indexOf("function messageCopyButton"),
    app.indexOf("function renderMessage(role"));
  assert.match(fn, /const text = wrap\.dataset\.content \|\| "";/);
  assert.match(fn, /copyText\(text, role === "assistant" \? "Reply" : "Prompt"\);/);
  assert.doesNotMatch(fn, /querySelector\("\.body"\)|innerHTML|dataset\.reasoning/);
});

test("empty or streaming bubbles offer no Copy until finalized", () => {
  assert.match(app,
    /btn\.hidden = !\(wrap\.dataset\.content \|\| ""\)\.trim\(\);/);
  const remember = app.slice(app.indexOf("function rememberAssistantContent"),
    app.indexOf("/* Per-message Copy"));
  assert.match(remember, /refreshMessageCopy\(wrap\);/);
  /* The whole row hides when nothing in it applies. */
  assert.match(app,
    /actions\.hidden = !\[\.\.\.actions\.children\]\.some\(\(el\) => !el\.hidden\);/);
  assert.match(css, /\.msg-actions\[hidden\] \{ display: none !important; \}/);
});

test("user Edit/Regenerate survive beside Copy, ordinal-gated as before", () => {
  assert.match(app, /if \(role === "user" && opts\.ordinal != null\) \{/);
  assert.match(app, /actions\.append\(editBtn, regenBtn\);/);
  assert.match(app, /refreshRegenerateButtons\(\);/);
});

test("hover and keyboard focus reveal the actions, as before", () => {
  assert.match(css,
    /\.msg:hover \.msg-actions, \.msg:focus-within \.msg-actions/);
});

test("/copy stays the last-reply shortcut, error bubbles excluded", () => {
  assert.match(app, /querySelectorAll\("\.msg\.assistant:not\(\.error\)"\)/);
  assert.match(app, /copyText\(last\.dataset\.content, "Last reply"\);/);
});

test("labels localised EN/AR and relabelled on locale switch", () => {
  assert.match(i18n, /copyMessage: "Copy"/);
  assert.match(i18n, /copyReplyTitle: "Copy this reply as raw Markdown \(reasoning not included\)"/);
  assert.match(i18n, /copyPromptTitle: "Copy this prompt exactly as typed \(attached images not included\)"/);
  assert.match(i18n, /copyMessage: "نسخ"/);
  assert.match(i18n, /copyReplyTitle: "نسخ هذا الرد/);
  assert.match(i18n, /copyPromptTitle: "نسخ هذا الطلب/);
  const locale = app.slice(app.indexOf("function applyLocale"),
    app.indexOf("// ---------------------------------------------------------------- onboarding"));
  assert.match(locale, /querySelectorAll\("\.msg-copy-btn"\)/);
});

test("Settings documents it; DEMO scene stages earlier reply + reasoning-only", () => {
  assert.match(html, /Hover \(or keyboard-focus\) any message for its <strong>Copy<\/strong> button/);
  assert.match(app, /scene === "copy-message"/);
  assert.match(app, /it is not the last reply \(DEMO/);
  assert.match(app, /reasoning-only step has no reply text, so it offers no Copy/);
  assert.match(shots, /"drafts", "latest", "copy-message",\s*"prompt-nav",\s*"session-nav",\s*"pin-archive-slash",\s*"delete-slash",\s*"stop-slash",\s*"slash-strict",\s*"slash-typo",\s*"remember-slash",\s*"connect-slash",\s*"variant",\s*"language",\s*"settings-section",\s*"tasks-slash",\s*"model-slash",\s*"search-slash", "export-format", "export-sanitize-desktop", "new-title", "resume-slash",\s*"mcp-slash", "diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
