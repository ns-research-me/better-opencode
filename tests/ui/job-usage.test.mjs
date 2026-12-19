/* Round 272: system-agent job usage (title /
 * compaction / summary) is recorded by kind and
 * shown in the usage panel; round 273 adds
 * subagent-child steps under their own kind —
 * by-kind split when a job/child has recorded
 * anything, kind label on recent rows, DEMO mock
 * carries all of them, and the
 * /summarize toast names recorded usage only when
 * the shell reports it (an older shell without the
 * fields makes no claim). Kind labels are
 * whitelisted, never rendered raw.
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const app = readFileSync(join(root, "ui/app.js"), "utf8");
const checkUi = readFileSync(join(root, "scripts/check-ui.mjs"), "utf8");

test("DEMO usage carries by_kind and kinded recent rows", () => {
  const demo = app.slice(app.indexOf("/* DEMO usage mirrors"),
    app.indexOf("const DEMO_FILES"));
  assert.match(demo, /by_kind: \[/);
  assert.match(demo, /kind: "turn"/);
  assert.match(demo, /kind: "title"/);
  assert.match(demo, /kind: "summary"/);
  assert.match(demo, /kind: "subagent"/);
  assert.match(demo, /Round 272/);
});

test("panel renders by-kind split and whitelisted kind labels", () => {
  assert.match(app, /usage-by-kind/);
  assert.match(app, /\["turn", "subagent", "title", "compaction", "summary"\]\.includes\(row\.kind\)/);
  assert.match(app, /rec\.kind === "subagent"/);
  assert.match(app, /\["title", "compaction", "summary"\]\.includes\(rec\.kind\)/);
  assert.match(app, /rec\.kind \+ " job/);
  // Turn-only / older-shell summaries read as before.
  assert.match(app, /kindRows\.some\(\(row\) => row\.kind !== "turn"\)/);
});

test("summarize toast names recorded usage only from shell fields", () => {
  assert.match(app, /outcome\.usage_recorded/);
  assert.match(app, /recorded as a summary job/);
  assert.match(app, /outcome\.usage_total_tokens != null/);
  // DEMO outcome: mock usage, recorded nowhere.
  assert.match(app, /usage_recorded: false/);
});

test("settings small-model row states job usage recording", () => {
  assert.match(app, /each job call's reported usage is/);
  assert.match(app, /recorded against the session by kind/);
});

test("check-ui asserts the usage scene kind split", () => {
  assert.match(checkUi, /By kind:/);
  assert.match(checkUi, /summary job/);
  assert.match(checkUi, /usage subagent row/);
});
