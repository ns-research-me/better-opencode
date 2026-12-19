/* Round 185 line wrap: long lines scrolled
 * sideways in transcript code blocks and per-hunk
 * review with no way to wrap them, and the diff
 * pane's Wrap button reset every launch. Now one
 * preference covers all three surfaces: /wrap
 * [status|on|off|toggle], Alt+Z, palette entries,
 * Settings -> Appearance and the diff Wrap button
 * share one runner, persisted locally as
 * boc.wrapLines and resolved before first paint;
 * DEMO persists nothing. Display only, every verb
 * acts mid-turn and beside a permission prompt
 * without answering it; terminal/tool-card output
 * already wrap either way and status says so.
 * Parser, status text and runner exercised for
 * real; wiring is static contract; the DEMO scene
 * exercises the real handler in check-ui.mjs.
 * UI-only: no core/CLI/shell change (shell still
 * uncompiled on this VM — missing webkit2gtk/gtk).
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
const init = read("ui/theme-init.js");
const shots = read("scripts/screenshots.mjs");
const checks = read("scripts/check-ui.mjs");

const helperSrc = app.slice(
  app.indexOf("function applyWrapLines"),
  app.indexOf("function parseShellSlash"));

function harness(opts = {}) {
  const state = {
    wrapLines: !!opts.on,
    turnInFlight: !!opts.turnInFlight,
    pendingPermission: !!opts.pendingPermission,
    promptQueue: opts.queue || [],
  };
  const toasts = [];
  const stored = [];
  const classes = new Set();
  const diffBody = { classList: {
    toggle(name, force) {
      if (force) classes.add(name);
      else classes.delete(name);
    },
    contains: (name) => classes.has(name),
  } };
  const diffBtn = { attrs: {},
    setAttribute(k, v) { this.attrs[k] = v; } };
  const prefBtns = ["off", "on"].map((pref) => ({
    attrs: {},
    getAttribute: () => pref,
    setAttribute(k, v) { this.attrs[k] = v; },
  }));
  const rootEl = { dataset: {} };
  const document = {
    documentElement: rootEl,
    querySelectorAll: (sel) =>
      sel === "[data-wrap-pref]" ? prefBtns : [],
  };
  const $ = (id) => id === "diff-body" ? diffBody
    : id === "diff-wrap" ? diffBtn : null;
  const make = new Function("state", "toast", "announce",
    "DEMO", "storageSet", "document", "$",
    helperSrc +
    "\nreturn { parseWrapSlash, wrapStatusText," +
    " runWrapSlash, applyWrapLines };");
  const api = make(state, (msg) => toasts.push(msg),
    () => {}, !!opts.demo,
    (k, v) => stored.push([k, v]), document, $);
  return { ...api, state, toasts, stored, rootEl,
    diffBody, diffBtn, prefBtns };
}

test("bare/status/report only report", () => {
  const h = harness();
  for (const arg of ["", "status", "REPORT", "check"]) {
    assert.deepEqual(h.parseWrapSlash(arg),
      { action: "status" }, arg);
  }
});

test("on/off/toggle parse, case-insensitively", () => {
  const h = harness();
  for (const arg of ["on", "ON", "enable", "yes"]) {
    assert.deepEqual(h.parseWrapSlash(arg),
      { action: "set", on: true }, arg);
  }
  for (const arg of ["off", "OFF", "disable", "no"]) {
    assert.deepEqual(h.parseWrapSlash(arg),
      { action: "set", on: false }, arg);
  }
  assert.deepEqual(h.parseWrapSlash("toggle"),
    { action: "toggle" });
});

test("unknown arguments refuse unrepeated", () => {
  const h = harness();
  for (const arg of ["frobnicate-secret", "on please",
      "maybe", "1"]) {
    const parsed = h.parseWrapSlash(arg);
    assert.match(parsed.error, /Usage: \/wrap/, arg);
    assert.ok(!parsed.error.includes(arg), arg);
    assert.match(parsed.error, /Nothing was changed/, arg);
  }
});

test("status names state, scope and honest limits", () => {
  const h = harness();
  const off = h.wrapStatusText({ on: false });
  assert.match(off, /Line wrap is off/);
  assert.match(off, /code blocks/);
  assert.match(off, /diff pane and per-hunk review/);
  assert.match(off, /scroll sideways/);
  assert.match(off, /already wrap either way/);
  assert.match(off, /Display only/);
  assert.match(off, /what Copy copies/);
  assert.match(off, /Stored locally as boc\.wrapLines/);
  const on = h.wrapStatusText({ on: true, demo: true });
  assert.match(on, /Line wrap is on/);
  assert.match(on, /wrap instead of scrolling sideways/);
  assert.match(on, /DEMO: nothing persists/);
});

test("status mid-turn: queue and permission named", () => {
  const h = harness();
  const text = h.wrapStatusText({ on: true,
    turnRunning: true, queued: 2,
    permissionWaiting: true });
  assert.match(text, /A turn is running/);
  assert.match(text, /does not steer or stop it/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /does not answer it/);
  assert.match(h.wrapStatusText({ on: true, queued: 1 }),
    /1 queued prompt is unaffected/);
});

test("runner: status changes and stores nothing", () => {
  const h = harness({ on: true, turnInFlight: true,
    queue: [{ text: "x" }] });
  assert.equal(h.runWrapSlash("status"), true);
  assert.equal(h.state.wrapLines, true);
  assert.equal(h.stored.length, 0);
  assert.match(h.toasts[0], /Line wrap is on/);
});

test("runner: on syncs dataset, diff, buttons, storage", () => {
  const h = harness();
  assert.equal(h.runWrapSlash("on"), true);
  assert.equal(h.state.wrapLines, true);
  assert.equal(h.rootEl.dataset.wrapLines, "on");
  assert.equal(h.diffBody.classList.contains("wrap"), true);
  assert.equal(h.diffBtn.attrs["aria-pressed"], "true");
  assert.equal(h.prefBtns[0].attrs["aria-pressed"], "false");
  assert.equal(h.prefBtns[1].attrs["aria-pressed"], "true");
  assert.deepEqual(h.stored, [["boc.wrapLines", "1"]]);
  assert.match(h.toasts[0], /Line wrap: on/);
  assert.equal(h.runWrapSlash("off"), true);
  assert.equal(h.state.wrapLines, false);
  assert.equal(h.rootEl.dataset.wrapLines, "off");
  assert.equal(h.diffBody.classList.contains("wrap"), false);
  assert.deepEqual(h.stored[1], ["boc.wrapLines", "0"]);
});

test("runner: toggle flips; already-set named, stores nothing", () => {
  const h = harness();
  assert.equal(h.runWrapSlash("toggle"), true);
  assert.equal(h.state.wrapLines, true);
  assert.equal(h.runWrapSlash("toggle"), true);
  assert.equal(h.state.wrapLines, false);
  const same = harness({ on: true });
  assert.equal(same.runWrapSlash("on"), true);
  assert.match(same.toasts[0],
    /Already set: line wrap is on/);
  assert.equal(same.stored.length, 0);
});

test("runner: refusal changes nothing; DEMO stores nothing", () => {
  const h = harness({ on: true });
  assert.equal(h.runWrapSlash("frobnicate-secret"), false);
  assert.equal(h.state.wrapLines, true);
  assert.equal(h.stored.length, 0);
  assert.ok(!h.toasts[0].includes("frobnicate-secret"));
  const demo = harness({ demo: true });
  assert.equal(demo.runWrapSlash("on"), true);
  assert.equal(demo.state.wrapLines, true);
  assert.equal(demo.stored.length, 0);
  assert.match(demo.toasts[0], /DEMO: nothing persists/);
});

test("stored value resolved before first paint, default off", () => {
  assert.match(init,
    /localStorage\.getItem\("boc\.wrapLines"\) === "1"/);
  assert.match(init, /dataset\.wrapLines/);
  assert.match(app,
    /dataset\.wrapLines === "on"/);
});

test("CSS wraps code, diff and review only when on", () => {
  assert.match(css,
    /html\[data-wrap-lines="on"\] \.code-wrap pre/);
  assert.match(css,
    /html\[data-wrap-lines="on"\] \.diff-body \.diff-line/);
  assert.match(css,
    /html\[data-wrap-lines="on"\] \.review-lines \.diff-line/);
});

test("slash, palette, keys, Settings, DEMO wiring", () => {
  assert.match(app, /case "wrap": \{/);
  assert.match(app, /runWrapSlash\(rest\)/);
  assert.match(app, /wrap: "Line wrap/);
  assert.match(app, /"shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /"Toggle line wrap"/);
  assert.match(app, /"Line wrap: On"/);
  assert.match(app, /"Line wrap: Off"/);
  assert.match(app, /"Line wrap status \(change nothing\)"/);
  /* Mid-turn path: every verb joins immediately,
   * custom wins, an invalid word keeps its text. */
  assert.match(app, /Round 185: \/wrap acts/);
  assert.match(app, /parseWrapSlash\(wrapMatch\[2\]/);
  /* Alt+Z works beside a permission prompt: it is
   * handled before the blocked-shortcut block, and
   * the diff Wrap button shares the runner. */
  const keyAt = app.indexOf('e.key.toLowerCase() === "z"');
  const blockedAt = app.indexOf(
    "if (mod && !e.altKey && !state.pendingPermission)");
  assert.ok(keyAt > 0 && blockedAt > keyAt);
  assert.match(app, /\$\("diff-wrap"\)\.addEventListener/);
  assert.match(html, /data-wrap-pref="off"/);
  assert.match(html, /data-wrap-pref="on"/);
  assert.match(html, /<kbd>Alt\+Z<\/kbd>/);
  assert.match(app, /scene === "wrap-slash"/);
  assert.match(shots, /"zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=wrap-slash/);
  assert.match(checks, /wrap slash verbs did not fail/);
});
