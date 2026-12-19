/* Round 195 composer autocorrect:
 * spellcheck (round 194) only marks
 * text, but the composer carried no
 * autocorrect or autocapitalize
 * attribute at all, so on a platform
 * or keyboard that corrects as you
 * type an identifier, path or flag
 * could be silently rewritten or
 * capitalised before it was sent. Now
 * /autocorrect [status|system|on|off|
 * toggle], palette entries and
 * Settings -> Appearance share one
 * runner, persisted locally as
 * boc.autocorrect (validated, system
 * default — both attributes absent,
 * exactly as before — resolved before
 * first paint, attributes applied at
 * init); DEMO persists nothing and
 * starts at system. Composer only:
 * the terminal, find bar, palette and
 * key fields are unchanged and
 * /spellcheck is separate; the
 * autocorrect attribute is
 * non-standard and some platforms
 * ignore it, this app itself never
 * rewrites text and changing the
 * setting never undoes a correction
 * already made; every verb acts
 * mid-turn and beside a permission
 * prompt without answering it. Parser,
 * status text and runner exercised;
 * wiring is static contract; the DEMO
 * scene exercises the real handlers in
 * check-ui.mjs. UI-only: no
 * core/CLI/shell change (shell still
 * uncompiled on this VM — missing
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
const i18n = read("ui/i18n.js");
const themeInit = read("ui/theme-init.js");
const shots = read("scripts/screenshots.mjs");
const checks = read("scripts/check-ui.mjs");

const helperSrc = app.slice(
  app.indexOf("const AUTOCORRECT_MODES"),
  app.indexOf("function parseShellSlash"));

function harness(opts = {}) {
  const state = {
    autocorrect: opts.mode || "system",
    turnInFlight: !!opts.turnInFlight,
    pendingPermission: !!opts.pendingPermission,
    promptQueue: opts.queue || [],
  };
  const toasts = [];
  const stored = [];
  const prefBtns = ["system", "on", "off"].map((pref) => ({
    attrs: {},
    getAttribute: () => pref,
    setAttribute(k, v) { this.attrs[k] = v; },
  }));
  const composer = {
    attrs: {},
    getAttribute(k) {
      return k in this.attrs ? this.attrs[k] : null;
    },
    setAttribute(k, v) { this.attrs[k] = v; },
    removeAttribute(k) { delete this.attrs[k]; },
  };
  const rootEl = { dataset: {} };
  const document = {
    documentElement: rootEl,
    getElementById: (id) =>
      id === "composer-input" ? composer : null,
    querySelectorAll: (sel) =>
      sel === "[data-autocorrect-pref]" ? prefBtns : [],
  };
  const make = new Function("state", "toast", "announce",
    "DEMO", "storageSet", "document",
    helperSrc +
    "\nreturn { parseAutocorrectSlash," +
    " autocorrectStatusText, runAutocorrectSlash," +
    " applyAutocorrect, validAutocorrectPref };");
  const api = make(state, (msg) => toasts.push(msg),
    () => {}, !!opts.demo,
    (k, v) => stored.push([k, v]), document);
  return { ...api, state, toasts, stored, rootEl,
    prefBtns, composer };
}

test("bare/status/report only report", () => {
  const h = harness();
  for (const arg of ["", "status", "REPORT", "check"]) {
    assert.deepEqual(h.parseAutocorrectSlash(arg),
      { action: "status" }, arg);
  }
});

test("system/on/off and default parse", () => {
  const h = harness();
  for (const arg of ["system", "on", "off"]) {
    assert.deepEqual(h.parseAutocorrectSlash(arg),
      { action: "set", mode: arg }, arg);
  }
  assert.deepEqual(h.parseAutocorrectSlash("default"),
    { action: "set", mode: "system" });
  assert.deepEqual(h.parseAutocorrectSlash("toggle"),
    { action: "toggle" });
  assert.deepEqual(h.parseAutocorrectSlash("cycle"),
    { action: "toggle" });
});

test("unknown arguments refuse unrepeated", () => {
  const h = harness();
  for (const arg of ["frobnicate-secret",
      "sometimes", "off please", "true", "yes"]) {
    const parsed = h.parseAutocorrectSlash(arg);
    assert.match(parsed.error, /Usage: \/autocorrect/,
      arg);
    assert.ok(!parsed.error.includes(arg), arg);
    assert.match(parsed.error, /Nothing was changed/,
      arg);
  }
});

test("hand-edited stored values fall back to system", () => {
  const h = harness();
  assert.equal(h.validAutocorrectPref("bogus"), "system");
  assert.equal(h.validAutocorrectPref("auto"), "system");
  assert.equal(h.validAutocorrectPref("off"), "off");
  assert.equal(h.validAutocorrectPref(undefined), "system");
});

test("status names mode and honest limits", () => {
  const h = harness();
  const system = h.autocorrectStatusText(
    { mode: "system" });
  assert.match(system, /Autocorrect is system/);
  assert.match(system, /\(the default\)/);
  assert.match(system, /no autocorrect or/);
  assert.match(system, /exactly as before/);
  assert.match(system, /Composer only/);
  assert.match(system, /non-standard/);
  assert.match(system, /never rewrites text/);
  assert.match(system, /never undoes/);
  assert.match(system, /does not stop squiggles/);
  assert.match(system,
    /Stored locally as boc\.autocorrect/);
  const off = h.autocorrectStatusText(
    { mode: "off", demo: true });
  assert.match(off, /Autocorrect is off/);
  assert.match(off, /left as typed/);
  assert.match(off, /DEMO: nothing persists/);
  assert.match(h.autocorrectStatusText(
    { mode: "bogus" }), /Autocorrect is system/);
});

test("status mid-turn: queue and permission named", () => {
  const h = harness();
  const text = h.autocorrectStatusText(
    { mode: "on", turnRunning: true,
      queued: 2, permissionWaiting: true });
  assert.match(text, /A turn is running/);
  assert.match(text, /does not steer or stop it/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /does not answer it/);
  assert.match(h.autocorrectStatusText(
    { mode: "off", queued: 1 }),
    /1 queued prompt is unaffected/);
});

test("runner: status changes and stores nothing", () => {
  const h = harness({ mode: "off",
    turnInFlight: true, queue: [{ text: "x" }] });
  assert.equal(h.runAutocorrectSlash("status"), true);
  assert.equal(h.state.autocorrect, "off");
  assert.equal(h.stored.length, 0);
  assert.match(h.toasts[0], /Autocorrect is off/);
});

test("runner: off sets attributes, syncs, stores", () => {
  const h = harness();
  assert.equal(h.runAutocorrectSlash("off"), true);
  assert.equal(h.state.autocorrect, "off");
  assert.equal(h.rootEl.dataset.autocorrect, "off");
  assert.equal(h.composer.getAttribute("autocorrect"),
    "off");
  assert.equal(h.composer.getAttribute("autocapitalize"),
    "none");
  assert.equal(h.prefBtns[0].attrs["aria-pressed"],
    "false");
  assert.equal(h.prefBtns[1].attrs["aria-pressed"],
    "false");
  assert.equal(h.prefBtns[2].attrs["aria-pressed"],
    "true");
  assert.deepEqual(h.stored,
    [["boc.autocorrect", "off"]]);
  assert.match(h.toasts[0], /Autocorrect: off/);
  assert.match(h.toasts[0],
    /already typed is unchanged/);
});

test("runner: system removes both attributes", () => {
  const h = harness({ mode: "on" });
  h.applyAutocorrect("on", false);
  assert.equal(h.composer.getAttribute("autocorrect"),
    "on");
  assert.equal(h.composer.getAttribute("autocapitalize"),
    "sentences");
  assert.equal(h.runAutocorrectSlash("system"), true);
  assert.equal(h.composer.getAttribute("autocorrect"),
    null);
  assert.equal(h.composer.getAttribute("autocapitalize"),
    null);
  assert.match(h.toasts[0], /exactly as before/);
});

test("runner: toggle cycles system, on, off", () => {
  const h = harness();
  assert.equal(h.runAutocorrectSlash("toggle"), true);
  assert.equal(h.state.autocorrect, "on");
  assert.equal(h.runAutocorrectSlash("toggle"), true);
  assert.equal(h.state.autocorrect, "off");
  assert.equal(h.runAutocorrectSlash("toggle"), true);
  assert.equal(h.state.autocorrect, "system");
  assert.equal(h.composer.getAttribute("autocorrect"),
    null);
  assert.equal(h.composer.getAttribute("autocapitalize"),
    null);
  assert.deepEqual(h.stored,
    [["boc.autocorrect", "on"],
     ["boc.autocorrect", "off"],
     ["boc.autocorrect", "system"]]);
});

test("runner: already-set named; refusal; DEMO", () => {
  const h = harness({ mode: "off" });
  assert.equal(h.runAutocorrectSlash("off"), true);
  assert.match(h.toasts[0],
    /Already set: autocorrect is off/);
  assert.equal(h.stored.length, 0);
  assert.equal(
    h.runAutocorrectSlash("frobnicate-secret"), false);
  assert.equal(h.state.autocorrect, "off");
  assert.equal(h.stored.length, 0);
  assert.ok(!h.toasts[1].includes("frobnicate-secret"));
  const demo = harness({ demo: true });
  assert.equal(demo.runAutocorrectSlash("off"), true);
  assert.equal(demo.state.autocorrect, "off");
  assert.equal(demo.stored.length, 0);
  assert.match(demo.toasts[0],
    /DEMO: nothing persists/);
});

test("slash, palette, Settings, DEMO wiring", () => {
  assert.match(app, /case "autocorrect": \{/);
  assert.match(app, /runAutocorrectSlash\(rest\)/);
  assert.match(app, /autocorrect: "Composer autocorrect/);
  assert.match(app,
    /"spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /"Autocorrect: " \+ label/);
  assert.match(app,
    /"Autocorrect status \(change nothing\)"/);
  /* Mid-turn path: every verb joins immediately,
   * custom wins, an invalid word keeps its text. */
  assert.match(app, /Round 195: \/autocorrect acts/);
  assert.match(app,
    /parseAutocorrectSlash\(autocorrectMatch\[2\]/);
  /* Persisted validated, DEMO starts at system,
   * resolved before first paint. */
  assert.match(app, /autocorrect: DEMO \? "system"/);
  assert.match(app, /storageGet\("boc\.autocorrect"\)/);
  assert.match(themeInit, /boc\.autocorrect/);
  assert.match(themeInit, /dataset\.autocorrect/);
  assert.match(html, /data-autocorrect-pref="system"/);
  assert.match(html, /data-autocorrect-pref="on"/);
  assert.match(html, /data-autocorrect-pref="off"/);
  assert.match(html,
    /<kbd>\/autocorrect \[status\|system\|on\|off\|toggle\]<\/kbd>/);
  assert.match(i18n,
    /autocorrectGroup: "Composer autocorrect"/);
  assert.match(i18n,
    /autocorrectGroup: "التصحيح التلقائي/);
  assert.match(app, /scene === "autocorrect-slash"/);
  assert.match(shots,
    /"spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=autocorrect-slash/);
  assert.match(checks,
    /autocorrect slash verbs did not fail/);
});
