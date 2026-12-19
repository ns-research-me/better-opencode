/* Round 194 composer spellcheck: tab
 * size (round 193) made code render
 * narrower, but the composer carried no
 * spellcheck attribute at all, so
 * whether identifiers, paths and flags
 * in a prompt collected red squiggles
 * was whatever the platform default
 * happened to be. Now
 * /spellcheck [status|system|on|off|
 * toggle], palette entries and
 * Settings -> Appearance share one
 * runner, persisted locally as
 * boc.spellcheck (validated, system
 * default — attribute absent, exactly
 * as before — resolved before first
 * paint, attribute applied at init);
 * DEMO persists nothing and starts at
 * system. Composer only: the terminal,
 * find bar, palette and key fields keep
 * spellcheck=false; the dictionary is
 * the platform's and nothing is
 * corrected, so text typed and sent is
 * unchanged; every verb acts mid-turn
 * and beside a permission prompt
 * without answering it. Parser, status
 * text and runner exercised; wiring is
 * static contract; the DEMO scene
 * exercises the real handlers in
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
  app.indexOf("const SPELLCHECK_MODES"),
  app.indexOf("function parseShellSlash"));

function harness(opts = {}) {
  const state = {
    spellcheck: opts.mode || "system",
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
      sel === "[data-spellcheck-pref]" ? prefBtns : [],
  };
  const make = new Function("state", "toast", "announce",
    "DEMO", "storageSet", "document",
    helperSrc +
    "\nreturn { parseSpellcheckSlash," +
    " spellcheckStatusText, runSpellcheckSlash," +
    " applySpellcheck, validSpellcheckPref };");
  const api = make(state, (msg) => toasts.push(msg),
    () => {}, !!opts.demo,
    (k, v) => stored.push([k, v]), document);
  return { ...api, state, toasts, stored, rootEl,
    prefBtns, composer };
}

test("bare/status/report only report", () => {
  const h = harness();
  for (const arg of ["", "status", "REPORT", "check"]) {
    assert.deepEqual(h.parseSpellcheckSlash(arg),
      { action: "status" }, arg);
  }
});

test("system/on/off and default parse", () => {
  const h = harness();
  for (const arg of ["system", "on", "off"]) {
    assert.deepEqual(h.parseSpellcheckSlash(arg),
      { action: "set", mode: arg }, arg);
  }
  assert.deepEqual(h.parseSpellcheckSlash("default"),
    { action: "set", mode: "system" });
  assert.deepEqual(h.parseSpellcheckSlash("toggle"),
    { action: "toggle" });
  assert.deepEqual(h.parseSpellcheckSlash("cycle"),
    { action: "toggle" });
});

test("unknown arguments refuse unrepeated", () => {
  const h = harness();
  for (const arg of ["frobnicate-secret",
      "auto", "off please", "true", "yes"]) {
    const parsed = h.parseSpellcheckSlash(arg);
    assert.match(parsed.error, /Usage: \/spellcheck/,
      arg);
    assert.ok(!parsed.error.includes(arg), arg);
    assert.match(parsed.error, /Nothing was changed/,
      arg);
  }
});

test("hand-edited stored values fall back to system", () => {
  const h = harness();
  assert.equal(h.validSpellcheckPref("bogus"), "system");
  assert.equal(h.validSpellcheckPref("auto"), "system");
  assert.equal(h.validSpellcheckPref("off"), "off");
  assert.equal(h.validSpellcheckPref(undefined), "system");
});

test("status names mode and honest limits", () => {
  const h = harness();
  const system = h.spellcheckStatusText(
    { mode: "system" });
  assert.match(system, /Spellcheck is system/);
  assert.match(system, /\(the default\)/);
  assert.match(system, /no spellcheck attribute/);
  assert.match(system, /exactly as before/);
  assert.match(system, /Composer only/);
  assert.match(system, /dictionary, language/);
  assert.match(system, /corrects\s+nothing/);
  assert.match(system,
    /Stored locally as boc\.spellcheck/);
  const off = h.spellcheckStatusText(
    { mode: "off", demo: true });
  assert.match(off, /Spellcheck is off/);
  assert.match(off, /collect no squiggles/);
  assert.match(off, /DEMO: nothing persists/);
  assert.match(h.spellcheckStatusText(
    { mode: "bogus" }), /Spellcheck is system/);
});

test("status mid-turn: queue and permission named", () => {
  const h = harness();
  const text = h.spellcheckStatusText(
    { mode: "on", turnRunning: true,
      queued: 2, permissionWaiting: true });
  assert.match(text, /A turn is running/);
  assert.match(text, /does not steer or stop it/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /does not answer it/);
  assert.match(h.spellcheckStatusText(
    { mode: "off", queued: 1 }),
    /1 queued prompt is unaffected/);
});

test("runner: status changes and stores nothing", () => {
  const h = harness({ mode: "off",
    turnInFlight: true, queue: [{ text: "x" }] });
  assert.equal(h.runSpellcheckSlash("status"), true);
  assert.equal(h.state.spellcheck, "off");
  assert.equal(h.stored.length, 0);
  assert.match(h.toasts[0], /Spellcheck is off/);
});

test("runner: off sets attribute, syncs, stores", () => {
  const h = harness();
  assert.equal(h.runSpellcheckSlash("off"), true);
  assert.equal(h.state.spellcheck, "off");
  assert.equal(h.rootEl.dataset.spellcheck, "off");
  assert.equal(h.composer.getAttribute("spellcheck"),
    "false");
  assert.equal(h.prefBtns[0].attrs["aria-pressed"],
    "false");
  assert.equal(h.prefBtns[1].attrs["aria-pressed"],
    "false");
  assert.equal(h.prefBtns[2].attrs["aria-pressed"],
    "true");
  assert.deepEqual(h.stored,
    [["boc.spellcheck", "off"]]);
  assert.match(h.toasts[0], /Spellcheck: off/);
  assert.match(h.toasts[0],
    /text itself is unchanged/);
});

test("runner: system removes the attribute", () => {
  const h = harness({ mode: "on" });
  h.applySpellcheck("on", false);
  assert.equal(h.composer.getAttribute("spellcheck"),
    "true");
  assert.equal(h.runSpellcheckSlash("system"), true);
  assert.equal(h.composer.getAttribute("spellcheck"),
    null);
  assert.match(h.toasts[0], /exactly as before/);
});

test("runner: toggle cycles system, on, off", () => {
  const h = harness();
  assert.equal(h.runSpellcheckSlash("toggle"), true);
  assert.equal(h.state.spellcheck, "on");
  assert.equal(h.runSpellcheckSlash("toggle"), true);
  assert.equal(h.state.spellcheck, "off");
  assert.equal(h.runSpellcheckSlash("toggle"), true);
  assert.equal(h.state.spellcheck, "system");
  assert.equal(h.composer.getAttribute("spellcheck"),
    null);
  assert.deepEqual(h.stored,
    [["boc.spellcheck", "on"],
     ["boc.spellcheck", "off"],
     ["boc.spellcheck", "system"]]);
});

test("runner: already-set named; refusal; DEMO", () => {
  const h = harness({ mode: "off" });
  assert.equal(h.runSpellcheckSlash("off"), true);
  assert.match(h.toasts[0],
    /Already set: spellcheck is off/);
  assert.equal(h.stored.length, 0);
  assert.equal(
    h.runSpellcheckSlash("frobnicate-secret"), false);
  assert.equal(h.state.spellcheck, "off");
  assert.equal(h.stored.length, 0);
  assert.ok(!h.toasts[1].includes("frobnicate-secret"));
  const demo = harness({ demo: true });
  assert.equal(demo.runSpellcheckSlash("off"), true);
  assert.equal(demo.state.spellcheck, "off");
  assert.equal(demo.stored.length, 0);
  assert.match(demo.toasts[0],
    /DEMO: nothing persists/);
});

test("slash, palette, Settings, DEMO wiring", () => {
  assert.match(app, /case "spellcheck": \{/);
  assert.match(app, /runSpellcheckSlash\(rest\)/);
  assert.match(app, /spellcheck: "Composer spellcheck/);
  assert.match(app,
    /"tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /"Spellcheck: " \+ label/);
  assert.match(app,
    /"Spellcheck status \(change nothing\)"/);
  /* Mid-turn path: every verb joins immediately,
   * custom wins, an invalid word keeps its text. */
  assert.match(app, /Round 194: \/spellcheck acts/);
  assert.match(app,
    /parseSpellcheckSlash\(spellcheckMatch\[2\]/);
  /* Persisted validated, DEMO starts at system,
   * resolved before first paint. */
  assert.match(app, /spellcheck: DEMO \? "system"/);
  assert.match(app, /storageGet\("boc\.spellcheck"\)/);
  assert.match(themeInit, /boc\.spellcheck/);
  assert.match(themeInit, /dataset\.spellcheck/);
  assert.match(html, /data-spellcheck-pref="system"/);
  assert.match(html, /data-spellcheck-pref="on"/);
  assert.match(html, /data-spellcheck-pref="off"/);
  assert.match(html,
    /<kbd>\/spellcheck \[status\|system\|on\|off\|toggle\]<\/kbd>/);
  assert.match(i18n,
    /spellcheckGroup: "Composer spellcheck"/);
  assert.match(i18n,
    /spellcheckGroup: "التدقيق الإملائي/);
  assert.match(app, /scene === "spellcheck-slash"/);
  assert.match(shots,
    /"tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=spellcheck-slash/);
  assert.match(checks,
    /spellcheck slash verbs did not fail/);
});
