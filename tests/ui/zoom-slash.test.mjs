/* Round 184 interface zoom: the window had theme
 * and language preferences but no size one, so the
 * only lever was the OS display scale. Now /zoom
 * [status|in|out|reset|<percent>], Ctrl/Cmd+=/-/0,
 * palette entries and Settings -> Appearance scale
 * the whole window 75-200%, persisted locally as
 * boc.zoom and resolved before first paint; DEMO
 * persists nothing. Display only, every verb acts
 * mid-turn and beside a permission prompt without
 * answering it. Parser, status text and runner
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
const init = read("ui/theme-init.js");
const shots = read("scripts/screenshots.mjs");
const checks = read("scripts/check-ui.mjs");

const helperSrc = app.slice(
  app.indexOf("const ZOOM_MIN"),
  app.indexOf("function parseShellSlash"));

function harness(opts = {}) {
  const state = {
    zoom: opts.zoom ?? 100,
    turnInFlight: !!opts.turnInFlight,
    pendingPermission: !!opts.pendingPermission,
    promptQueue: opts.queue || [],
  };
  const toasts = [];
  const stored = [];
  const rootEl = { dataset: {}, style: {
    setProperty(k, v) { this[k] = v; } } };
  const document = {
    documentElement: rootEl,
    querySelectorAll: () => [],
  };
  const make = new Function("state", "toast", "announce",
    "DEMO", "storageSet", "document",
    helperSrc +
    "\nreturn { parseZoomSlash, zoomStatusText," +
    " runZoomSlash, applyZoom, validZoom };");
  const api = make(state, (msg) => toasts.push(msg),
    () => {}, !!opts.demo,
    (k, v) => stored.push([k, v]), document);
  return { ...api, state, toasts, stored, rootEl };
}

test("bare/status/report only report", () => {
  const h = harness();
  for (const arg of ["", "status", "REPORT", "check"]) {
    assert.deepEqual(h.parseZoomSlash(arg),
      { action: "status" }, arg);
  }
});

test("in/out/reset and exact percents parse", () => {
  const h = harness();
  for (const arg of ["in", "+", "bigger", "LARGER"]) {
    assert.equal(h.parseZoomSlash(arg).action, "in", arg);
  }
  for (const arg of ["out", "-", "smaller"]) {
    assert.equal(h.parseZoomSlash(arg).action, "out", arg);
  }
  assert.deepEqual(h.parseZoomSlash("reset"),
    { action: "set", pct: 100 });
  assert.deepEqual(h.parseZoomSlash("default"),
    { action: "set", pct: 100 });
  assert.deepEqual(h.parseZoomSlash("75"),
    { action: "set", pct: 75 });
  assert.deepEqual(h.parseZoomSlash("125%"),
    { action: "set", pct: 125 });
  assert.deepEqual(h.parseZoomSlash("200"),
    { action: "set", pct: 200 });
});

test("out of range and unknown refuse unrepeated", () => {
  const h = harness();
  for (const arg of ["74", "201", "500"]) {
    const parsed = h.parseZoomSlash(arg);
    assert.match(parsed.error, /outside the range/, arg);
    assert.ok(!parsed.error.includes(arg), arg);
  }
  for (const arg of ["frobnicate-secret", "125.5",
      "in please", "-10"]) {
    const parsed = h.parseZoomSlash(arg);
    assert.match(parsed.error, /Usage: \/zoom/, arg);
    assert.ok(!parsed.error.includes(arg), arg);
    assert.match(parsed.error, /Nothing was changed/, arg);
  }
});

test("status names size, scope and limits", () => {
  const h = harness();
  const text = h.zoomStatusText({ zoom: 125 });
  assert.match(text, /Zoom is 125%/);
  assert.match(text, /whole window scales/);
  assert.match(text, /layout reflows/);
  assert.match(text, /step by 10 points/);
  assert.match(text, /from 75 to 200/);
  assert.match(text, /Display only/);
  assert.match(text, /nothing is sent to a model/);
  assert.match(text, /Stored locally as boc\.zoom/);
  assert.match(h.zoomStatusText({ zoom: 100 }),
    /the default size/);
  assert.match(h.zoomStatusText({ zoom: 100, demo: true }),
    /DEMO: nothing persists/);
});

test("status mid-turn: queue and permission named", () => {
  const h = harness();
  const text = h.zoomStatusText({ zoom: 110,
    turnRunning: true, queued: 2,
    permissionWaiting: true });
  assert.match(text, /A turn is running/);
  assert.match(text, /does not steer or stop it/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /does not answer it/);
  assert.match(h.zoomStatusText({ zoom: 110, queued: 1 }),
    /1 queued prompt is unaffected/);
});

test("runner: status changes and stores nothing", () => {
  const h = harness({ zoom: 125, turnInFlight: true,
    queue: [{ text: "x" }] });
  assert.equal(h.runZoomSlash("status"), true);
  assert.equal(h.state.zoom, 125);
  assert.equal(h.stored.length, 0);
  assert.match(h.toasts[0], /Zoom is 125%/);
});

test("runner: steps, exact set, reset, persistence", () => {
  const h = harness();
  assert.equal(h.runZoomSlash("in"), true);
  assert.equal(h.state.zoom, 110);
  assert.equal(h.rootEl.dataset.zoom, "110");
  assert.equal(h.rootEl.style.zoom, "1.1");
  assert.equal(h.rootEl.style["--ui-zoom"], "1.1");
  assert.deepEqual(h.stored, [["boc.zoom", "110"]]);
  assert.equal(h.runZoomSlash("125%"), true);
  assert.equal(h.state.zoom, 125);
  assert.equal(h.runZoomSlash("out"), true);
  assert.equal(h.state.zoom, 115);
  assert.equal(h.runZoomSlash("reset"), true);
  assert.equal(h.state.zoom, 100);
  assert.match(h.toasts.at(-1), /Zoom: 100%/);
});

test("runner: limits and already-set are named", () => {
  const top = harness({ zoom: 200 });
  assert.equal(top.runZoomSlash("in"), true);
  assert.equal(top.state.zoom, 200);
  assert.match(top.toasts[0], /largest zoom, 200%/);
  assert.equal(top.stored.length, 0);
  const bottom = harness({ zoom: 75 });
  assert.equal(bottom.runZoomSlash("out"), true);
  assert.equal(bottom.state.zoom, 75);
  assert.match(bottom.toasts[0], /smallest zoom, 75%/);
  const same = harness({ zoom: 125 });
  assert.equal(same.runZoomSlash("125"), true);
  assert.match(same.toasts[0], /Already set: zoom is 125%/);
  assert.equal(same.stored.length, 0);
  /* A step that would overshoot lands on the limit. */
  const near = harness({ zoom: 195 });
  assert.equal(near.runZoomSlash("in"), true);
  assert.equal(near.state.zoom, 200);
});

test("runner: refusal changes nothing; DEMO stores nothing", () => {
  const h = harness({ zoom: 110 });
  assert.equal(h.runZoomSlash("frobnicate-secret"), false);
  assert.equal(h.state.zoom, 110);
  assert.equal(h.stored.length, 0);
  assert.ok(!h.toasts[0].includes("frobnicate-secret"));
  const demo = harness({ demo: true });
  assert.equal(demo.runZoomSlash("in"), true);
  assert.equal(demo.state.zoom, 110);
  assert.equal(demo.stored.length, 0);
  assert.match(demo.toasts[0], /DEMO: nothing persists/);
});

test("stored values are validated before use", () => {
  const h = harness();
  assert.equal(h.validZoom("125"), 125);
  assert.equal(h.validZoom(75), 75);
  for (const bad of ["500", "12.5", "abc", null, 0]) {
    assert.equal(h.validZoom(bad), 100, String(bad));
  }
  assert.match(init, /localStorage\.getItem\("boc\.zoom"\)/);
  assert.match(init, /storedZoom >= 75/);
  assert.match(init, /dataset\.zoom/);
  assert.match(init, /style\.zoom/);
});

test("slash, palette, keys, Settings, DEMO wiring", () => {
  assert.match(app, /case "zoom": \{/);
  assert.match(app, /runZoomSlash\(rest\)/);
  assert.match(app, /zoom: "Interface zoom/);
  assert.match(app, /"shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /"Zoom in"/);
  assert.match(app, /"Zoom out"/);
  assert.match(app, /"Reset zoom to 100%"/);
  assert.match(app, /"Zoom status \(change nothing\)"/);
  /* Mid-turn path: every verb joins immediately,
   * custom wins, an invalid word keeps its text. */
  assert.match(app, /Round 184: \/zoom acts/);
  assert.match(app, /parseZoomSlash\(zoomMatch\[2\]/);
  /* Keyboard zoom works beside a permission prompt:
   * it is handled before the blocked-shortcut block. */
  const keyAt = app.indexOf('["=", "+", "-", "_", "0"]');
  const blockedAt = app.indexOf(
    "if (mod && !e.altKey && !state.pendingPermission)");
  assert.ok(keyAt > 0 && blockedAt > keyAt);
  assert.match(html, /data-zoom-action="out"/);
  assert.match(html, /data-zoom-action="in"/);
  assert.match(html, /data-zoom-action="reset"/);
  assert.match(html, /data-zoom-value/);
  assert.match(html,
    /<kbd>Ctrl\+= \/ Ctrl\+- \/ Ctrl\+0<\/kbd>/);
  assert.match(app, /scene === "zoom-slash"/);
  assert.match(shots, /"shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=zoom-slash/);
  assert.match(checks, /zoom slash verbs did not fail/);
});
