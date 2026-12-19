/* Round 182 stop status: bare /stop acted
 * immediately mid-turn since round 103, but it was
 * the remaining built-in with no status verb —
 * asking whether a turn is running, a stop is
 * already on its way, or a !shell command with no
 * backend stop is the busy thing meant reading
 * the Stop button by eye, and /stop status
 * refused as an argument. Now status/report
 * reports that state already here, stopping,
 * sending and contacting nothing; bare is
 * unchanged. Parser, status text and runner
 * exercised for real; wiring is static contract;
 * the DEMO scene exercises the real handler in
 * check-ui.mjs. UI-only: no core/CLI/shell change
 * (shell still uncompiled on this VM — missing
 * webkit2gtk/gtk).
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
const checks = read("scripts/check-ui.mjs");

const helperSrc = app.slice(app.indexOf("function parseStopSlash"),
  app.indexOf("async function stopTurn() {"));

function harness(opts = {}) {
  const state = {
    turnInFlight: !!opts.turnInFlight,
    sending: !!opts.sending,
    stopRequested: !!opts.stopRequested,
    pendingPermission: !!opts.pendingPermission,
    promptQueue: opts.queue || [],
    queueHeld: !!opts.queueHeld,
  };
  const toasts = [];
  const calls = [];
  const make = new Function("state", "toast", "announce",
    "DEMO", "stopTurn",
    helperSrc +
    "\nreturn { parseStopSlash, stopStatusText," +
    " runStopSlash };");
  const api = make(state, (msg) => toasts.push(msg),
    () => {}, !!opts.demo,
    () => { calls.push("stopTurn"); });
  return { ...api, state, toasts, calls };
}

test("status/report join; bare unchanged", () => {
  const h = harness();
  for (const arg of ["status", "REPORT"]) {
    assert.deepEqual(h.parseStopSlash(arg),
      { action: "status" }, arg);
  }
  assert.deepEqual(h.parseStopSlash(""),
    { action: "stop" });
  assert.deepEqual(h.parseStopSlash("  "),
    { action: "stop" });
});

test("only exact words are verbs; unknown unrepeated", () => {
  const h = harness();
  for (const arg of ["now", "status please",
      "sekritword", "-- status"]) {
    const parsed = h.parseStopSlash(arg);
    assert.match(parsed.error,
      /does not know that word/, arg);
    assert.match(parsed.error,
      /Nothing was stopped or sent/, arg);
    assert.ok(!parsed.error.includes("sekritword"));
  }
});

test("idle: nothing running, no snapshot claimed", () => {
  const h = harness();
  const text = h.stopStatusText({});
  assert.match(text, /no model turn is running/);
  assert.match(text, /nothing to stop/);
  assert.match(text, /Status stopped and sent nothing/);
  assert.match(text, /contacted no backend/);
  assert.ok(!text.includes("Snapshot only"));
});

test("running: bare consequences named, snapshot", () => {
  const h = harness();
  const text = h.stopStatusText({ turnInFlight: true });
  assert.match(text, /a model turn is running/);
  assert.match(text, /close a waiting permission prompt/);
  assert.match(text, /hold queued prompts/);
  assert.match(text, /not be rolled back/);
  assert.match(text, /Snapshot only/);
});

test("already stopping and !shell named distinctly", () => {
  const h = harness();
  const stopping = h.stopStatusText(
    { turnInFlight: true, stopRequested: true });
  assert.match(stopping, /a stop is already on its way/);
  assert.match(stopping, /does not hurry or cancel/);
  const shell = h.stopStatusText({ sending: true });
  assert.match(shell, /a !shell command is running/);
  assert.match(shell, /no backend stop/);
  assert.match(shell, /cannot stop it/);
  assert.ok(!shell.includes("Snapshot only"));
});

test("queue and permission reported, demo labelled", () => {
  const h = harness();
  const text = h.stopStatusText({ turnInFlight: true,
    queued: 2, permissionWaiting: true, demo: true });
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /would hold them/);
  assert.match(text, /does not answer it/);
  assert.match(text, /would close it with its turn/);
  assert.match(text, /DEMO: simulated turn state/);
  const held = h.stopStatusText(
    { queued: 1, queueHeld: true });
  assert.match(held, /1 queued prompt is unaffected/);
  assert.match(held, /Send next now resumes it/);
});

test("runner: status stops and sends nothing", () => {
  const h = harness({ turnInFlight: true, sending: true,
    queue: [{ text: "x" }] });
  assert.equal(h.runStopSlash("status"), true);
  assert.equal(h.calls.length, 0);
  assert.equal(h.state.turnInFlight, true);
  assert.equal(h.state.stopRequested, false);
  assert.match(h.toasts[0], /a model turn is running/);
});

test("runner: bare still stops via stopTurn", () => {
  const h = harness({ turnInFlight: true, sending: true });
  assert.equal(h.runStopSlash(""), true);
  assert.deepEqual(h.calls, ["stopTurn"]);
  const idle = harness();
  assert.equal(idle.runStopSlash(""), true);
  assert.deepEqual(idle.calls, ["stopTurn"]);
});

test("runner: already-stopping and !shell bare named", () => {
  const stopping = harness(
    { turnInFlight: true, stopRequested: true });
  assert.equal(stopping.runStopSlash(""), true);
  assert.equal(stopping.calls.length, 0);
  assert.match(stopping.toasts[0],
    /A stop is already on its way/);
  const shell = harness({ sending: true });
  assert.equal(shell.runStopSlash(""), true);
  assert.equal(shell.calls.length, 0);
  assert.match(shell.toasts[0], /no backend stop/);
});

test("runner: bad word refuses, stops nothing", () => {
  const h = harness({ turnInFlight: true });
  assert.equal(h.runStopSlash("sekritword"), false);
  assert.equal(h.calls.length, 0);
  assert.ok(!h.toasts[0].includes("sekritword"));
  assert.match(h.toasts[0], /Usage: \/stop \[status\]/);
});

test("runner: permission reported, not answered", () => {
  const h = harness({ turnInFlight: true, sending: true,
    pendingPermission: true });
  assert.equal(h.runStopSlash("report"), true);
  assert.equal(h.state.pendingPermission, true);
  assert.match(h.toasts[0], /does not answer it/);
});

test("slash, palette, autocomplete, Settings, DEMO wiring", () => {
  assert.match(app, /case "stop": \{/);
  assert.match(app, /runStopSlash\(rest\)/);
  assert.match(app, /stop: "Stop the running turn/);
  assert.match(app,
    /status\/report reports whether one is running/);
  assert.match(app, /"Stop status \(stops nothing\)"/);
  assert.match(app, /"\/stop status"/);
  /* Mid-turn path: status joins bare immediately,
   * custom wins, bad word keeps the text. */
  assert.match(app, /Round 182: status\/report joins/);
  assert.match(app, /parseStopSlash\(stopMatch\[2\]/);
  assert.match(app,
    /parsed\.action === "status"\s*\? "\/stop status" : "\/stop"/);
  assert.match(html,
    /<kbd>\/stop \[status\]<\/kbd>/);
  assert.match(html,
    /and \/stop status and \/shell status; every other/);
  assert.match(app, /scene === "stop-status"/);
  assert.match(shots,
    /"help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=stop-status/);
  assert.match(checks, /stop status verbs did not fail/);
});
