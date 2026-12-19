/* Round 96 per-session composer drafts: unsent text + staged
 * images belong to the session they were typed in. Switching
 * sessions stashes the composer under the old session and
 * restores the new session's own draft (blank if none), so a
 * draft cannot be sent into the wrong session/project.
 * In-memory only (a prompt can contain a secret), capped,
 * deleted with its session. Static contract checks (the Tauri
 * shell cannot compile on the dev VM — missing webkit2gtk/gtk);
 * the DEMO scene exercises the real swap in check-ui.mjs.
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

test("drafts live in UI state only, never stored", () => {
  assert.match(app, /composerDrafts: new Map\(\)/);
  /* No storage key for drafts, in either direction. */
  assert.doesNotMatch(app, /storage(Set|Get)\("boc\.[^"]*draft/i);
  assert.match(app, /In-memory only, like history\/queue/);
  assert.match(html, /In-memory only, never stored/);
});

test("switching sessions stashes old, restores new; reload skips", () => {
  assert.match(app, /function stashComposerDraft\(id\)/);
  assert.match(app, /function restoreComposerDraft\(id\)/);
  assert.match(app,
    /if \(id !== state\.activeSessionId\) \{\n    stashComposerDraft\(state\.activeSessionId\);\n    restoreComposerDraft\(id\);\n  \}/);
  /* Stash reads the composer as it stands, so a sent/queued
   * prompt (composer cleared) overwrites its draft with blank
   * and cannot resurrect. */
  assert.match(app, /const text = \$\("composer-input"\)\.value;/);
  assert.match(app, /state\.composerDrafts\.delete\(key\);/);
  assert.match(app, /if \(text \|\| attachments\.length\)/);
});

test("staged images travel with their session's draft", () => {
  assert.match(app, /const attachments = state\.attachments;/);
  assert.match(app, /state\.composerDrafts\.set\(key, \{ text, attachments \}\)/);
  assert.match(app, /state\.attachments = draft \? draft\.attachments : \[\];/);
  assert.match(app, /renderAttachmentStrip\(\);/);
});

test("drafts are capped, oldest evicted first", () => {
  assert.match(app, /const MAX_COMPOSER_DRAFTS = 20;/);
  assert.match(app, /while \(state\.composerDrafts\.size > MAX_COMPOSER_DRAFTS\)/);
  assert.match(app,
    /state\.composerDrafts\.delete\(state\.composerDrafts\.keys\(\)\.next\(\)\.value\)/);
});

test("deleting a session deletes its draft, clears composer", () => {
  const del = app.slice(app.indexOf("async function deleteSession"));
  assert.match(del, /state\.composerDrafts\.delete\(s\.id\);/);
  assert.match(del, /if \(wasActive\) \{/);
  assert.match(del, /\$\("composer-input"\)\.value = "";/);
});

test("sidebar badge marks other sessions holding a draft", () => {
  assert.match(app, /function sessionHasDraft\(id\)/);
  assert.match(app,
    /sessionHasDraft\(s\.id\) && s\.id !== state\.activeSessionId/);
  assert.match(app, /class="draft-badge"/);
  assert.match(css, /\.draft-badge/);
  assert.match(i18n, /draftBadge: "draft"/);
  assert.match(i18n, /draftBadge: "مسودة"/);
  assert.match(html, /sidebar shows a <em>draft<\/em> badge/);
});

test("restore resets history navigation and closes menus", () => {
  const restore = app.slice(app.indexOf("function restoreComposerDraft"),
    app.indexOf("function sessionHasDraft"));
  assert.match(restore, /state\.promptHistoryIdx = null;/);
  assert.match(restore, /renderPromptHistoryIndicator\(\);/);
  assert.match(restore, /closeMentionMenu\(\);/);
  assert.match(restore, /closeSlashMenu\(\);/);
});

test("DEMO scene runs the real swap, labelled", () => {
  assert.match(app, /scene === "drafts"/);
  assert.match(app, /await selectSession\("demo-2"\)/);
  assert.match(app, /blankOnSwitch/);
  assert.match(app, /in-memory " \+\s*"only/);
});
