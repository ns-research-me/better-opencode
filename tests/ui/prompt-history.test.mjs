/* Round 88 prompt history: ArrowUp/ArrowDown recall submitted
 * composer text like a shell, with the unsent draft stashed and
 * restored. In-memory only (a prompt can contain a secret).
 * Static contract checks (the Tauri shell cannot compile on the
 * dev VM — missing webkit2gtk/gtk); the DEMO scene exercises the
 * real handler in scripts/check-ui.mjs.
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
const i18n = read("ui/i18n.js");

test("every non-blank submit is recorded, deduped and capped, never stored", () => {
  assert.match(app, /function recordPromptHistory/);
  assert.match(app, /recordPromptHistory\(text\);/);
  /* Consecutive duplicates once; cap drops the oldest. */
  assert.match(app, /promptHistory\[state\.promptHistory\.length - 1\] !== text/);
  assert.match(app, /const MAX_PROMPT_HISTORY = 50;/);
  assert.match(app, /promptHistory\.length > MAX_PROMPT_HISTORY/);
  /* In-memory only: no storage write for history. */
  assert.doesNotMatch(app, /storageSet\("[^"]*[Hh]istory/);
  assert.match(app, /never localStorage, since a/);
});

test("recall respects multiline caret and the mention menu", () => {
  assert.match(app, /function recallPromptHistory/);
  /* Up only from the first line, down only from the last. */
  assert.match(app, /input\.value\.slice\(0, caret\)\.includes\("\\n"\)/);
  assert.match(app, /input\.value\.slice\(caret\)\.includes\("\\n"\)/);
  /* Plain arrows only, and the mention-menu branch runs first. */
  const keydown = app.slice(app.indexOf('$("composer-input").addEventListener("keydown"'));
  assert.ok(keydown.indexOf("moveMentionSelection") <
    keydown.indexOf("recallPromptHistory"));
  assert.match(keydown, /!e\.shiftKey && !e\.ctrlKey && !e\.metaKey && !e\.altKey/);
  /* Draft stash/restore past the newest entry. */
  assert.match(app, /promptHistoryStash = input\.value/);
  assert.match(app, /input\.value = state\.promptHistoryStash/);
});

test("indicator, hint, Settings and DEMO scene document it", () => {
  assert.match(html, /id="history-indicator"/);
  assert.match(html, /<kbd>↑ \/ ↓<\/kbd>/);
  assert.match(html, /in-memory only, never stored/);
  assert.match(i18n, /↑ history/);
  assert.match(app, /scene === "history"/);
  assert.match(app, /DEMO \\u2014 mock prompts, nothing was sent/);
});
