/* Round 146 details by typing: /details had explicit on/off
 * since round 94, but no status (asking which state was in
 * force meant flipping it), an unknown word was echoed back
 * in the refusal, explicit show/hide said "already" and left
 * a hand-clicked card disagreeing with the preference, it
 * refused mid-turn, and DEMO wrote the preference to
 * storage. Now /details [show|hide|status] — bare still
 * toggles, show/hide explicit and re-applying, status
 * reporting preference and actual expanded count separately,
 * every verb immediate mid-turn. Parser and status text
 * exercised for real; wiring is static contract; the DEMO
 * scene exercises the real handlers in check-ui.mjs.
 * UI-only, no core/CLI/shell change; the shell remains
 * uncompiled on this VM (missing webkit2gtk/gtk).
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
const shots = read("scripts/screenshots.mjs");

const helperSrc = app.slice(app.indexOf("function parseDetailsSlash"),
  app.indexOf("function toolCardCounts"));
const make = new Function(helperSrc +
  "\nreturn { parseDetailsSlash, detailsStatusText };");
const n = make();

test("bare toggles; show/hide/status are explicit", () => {
  assert.deepEqual(n.parseDetailsSlash(""), { action: "toggle" });
  assert.deepEqual(n.parseDetailsSlash("toggle"),
    { action: "toggle" });
  for (const arg of ["show", "on", "expand", "open", "SHOW"]) {
    assert.deepEqual(n.parseDetailsSlash(arg),
      { action: "show" }, arg);
  }
  for (const arg of ["hide", "off", "collapse", "close"]) {
    assert.deepEqual(n.parseDetailsSlash(arg),
      { action: "hide" }, arg);
  }
  for (const arg of ["status", "report", "check"]) {
    assert.deepEqual(n.parseDetailsSlash(arg),
      { action: "status" }, arg);
  }
});

test("unknown and extra words refuse, unrepeated", () => {
  for (const arg of ["frobnicate-secret", "show please",
      "hide now", "status quo", "--yes", "2"]) {
    const err = n.parseDetailsSlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /Usage: \/details \[show\|hide\|status\]/);
    assert.match(err, /Nothing was changed/);
    assert.ok(!err.includes("secret"), "words must not be echoed");
    assert.ok(!err.includes("frobnicate"),
      "words must not be echoed");
  }
  /* The round-94 refusal echoed the word back; it is gone. */
  assert.ok(!app.includes("/details takes on or off"));
});

test("status text: preference and actual count, separately", () => {
  const shown = n.detailsStatusText(
    { shown: true, expandable: 3, expanded: 2, demo: false });
  assert.match(shown, /^Tool details are shown/);
  assert.match(shown, /2 of 3 expandable tool card\(s\)/);
  assert.match(shown, /new tool calls start expanded/);
  assert.match(shown, /count can differ from the preference/);
  assert.match(shown, /\/details hide collapses every card/);
  assert.ok(!shown.includes("DEMO"));
  /* Preference hidden, one card hand-opened: say both. */
  const hidden = n.detailsStatusText(
    { shown: false, expandable: 3, expanded: 1, demo: true });
  assert.match(hidden, /^Tool details are hidden/);
  assert.match(hidden, /1 of 3 expandable tool card\(s\)/);
  assert.match(hidden, /new tool calls start collapsed/);
  assert.match(hidden, /\/details show expands every card/);
  assert.match(hidden, /nothing is stored in the session/);
  assert.match(hidden, /DEMO: mock tool calls, nothing persists/);
});

test("explicit show/hide re-apply; DEMO stores nothing", () => {
  const fn = app.slice(app.indexOf("function toolCardCounts"),
    app.indexOf("/* Round 95: find in this session"));
  assert.match(fn, /if \(!DEMO\) \{\s*\n\s*storageSet\("boc\.showToolDetails"/);
  /* No "already" short-circuit: a hand-clicked card can
   * disagree with the preference, so explicit verbs always
   * go through the setter. */
  assert.ok(!fn.includes("Tool details are already shown"));
  assert.ok(!fn.includes("Tool details are already hidden"));
  assert.match(fn, /setToolDetails\(parsed\.action === "show"\)/);
  /* Cards with nothing to expand are not counted. */
  assert.match(fn, /if \(!bodyEl\) return; \/\/ nothing to expand/);
});

test("every verb acts immediately mid-turn, custom wins", () => {
  const queue = app.slice(app.indexOf("function queueSubmit"),
    app.indexOf("function holdQueue"));
  assert.match(queue, /detailsMatch/);
  assert.match(queue,
    /cmd\.name\.toLowerCase\(\) === "details"/);
  assert.match(queue, /runDetailsSlash\(detailsMatch\[2\] \|\| ""\)/);
  /* Before the permission refusal and the generic
   * does-not-queue refusal, like /thinking. */
  assert.ok(queue.indexOf("detailsMatch") <
    queue.indexOf("Answer the permission prompt first"));
  assert.ok(queue.indexOf("detailsMatch") <
    queue.indexOf("is a local action and does not"));
});

test("slash, palette, autocomplete, Settings, DEMO wiring", () => {
  assert.match(app, /case "details": \{/);
  assert.match(app, /runDetailsSlash\(rest\);/);
  assert.match(app,
    /details: "Tool cards \\u2014 bare toggles; show, hide or status/);
  assert.match(app,
    /"Tool details status \(tool cards\)",\s*"\s*\/details status"/);
  assert.match(app, /"\/details hide" : "\/details show"/);
  assert.match(html,
    /<kbd>\/details \[show\|hide\|status\]<\/kbd>/);
  assert.match(html, /re-apply to every card/);
  assert.match(html, /immediately mid-turn/);
  assert.match(app, /scene === "details-slash"/);
  assert.match(shots, /"thinking-slash", "details-slash",/);
});
