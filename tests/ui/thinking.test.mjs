/* Round 87 thinking: reasoning text streamed by the provider
 * (reasoning_delta) is kept on the stored assistant message by
 * core, shown collapsed in the UI, and toggled by /thinking.
 * Static contract checks (the Tauri shell cannot compile on the
 * dev VM — missing webkit2gtk/gtk).
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const html = read("ui/index.html");
const app = read("ui/app.js");
const css = read("ui/styles.css");

test("reasoning deltas render live and fold at step end", () => {
  assert.match(app, /function onReasoningDelta/);
  assert.match(app, /case "reasoning_delta":\s*\n\s*onReasoningDelta/);
  /* Live block streams open, folds on text/tool/done/error. */
  assert.match(app, /function finalizeLiveThinking/);
  assert.ok((app.match(/finalizeLiveThinking\(\)/g) || []).length >= 4);
  /* Plain text only: reasoning never goes through Markdown. */
  assert.match(app, /body\.textContent = text \|\| ""/);
  assert.match(css, /\.thinking-block/);
  assert.match(css, /body\.thinking-hidden \.thinking-block/);
});

test("stored reasoning reloads; /thinking toggles display only", () => {
  /* Reload path passes m.reasoning into the message render,
   * including reasoning-only (tool-call) assistant rows. */
  assert.match(app, /m\.reasoning/);
  assert.match(app, /reasoning\.trim\(\)/);
  assert.match(app, /opts\.reasoning/);
  /* Built-in slash + palette + Settings documentation; the
   * preference persists locally and storage is unaffected. */
  assert.match(app, /"init", "thinking", "details", "find", "remember", "connect",\s*"variant", "effort", "language", "lang",\s*"pin", "unpin", "archive", "unarchive", "delete", "stop",\s*"permissions", "tasks", "todos", "search", "sidebar", "project", "folder",\s*"worktree", "worktrees", "queue", "attach", "history", "notify", "tray",\s*"update", "updates", "setup", "wizard", "onboarding", "voice", "status", "mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /case "thinking":/);
  assert.match(app, /boc\.showThinking/);
  assert.match(app, /still stored with the session/);
  assert.match(html, /<kbd>\/thinking<\/kbd>/);
  /* DEMO scene is labelled mock reasoning. */
  assert.match(app, /scene === "thinking"/);
  assert.match(app, /DEMO — mock reasoning/);
});
