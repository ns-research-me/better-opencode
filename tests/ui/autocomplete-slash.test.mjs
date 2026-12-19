/* Round 196 composer autocomplete:
 * autocorrect (round 195) stops a
 * platform rewriting text, but the
 * composer carried no autocomplete
 * attribute at all, so whether the
 * platform may offer or remember
 * form-history suggestions for a
 * prompt — which can hold a secret —
 * was its default, with no way to ask
 * it not to. Now /autocomplete
 * [status|system|on|off|toggle],
 * palette entries and Settings ->
 * Appearance share one runner,
 * persisted locally as
 * boc.autocomplete (validated, system
 * default — attribute absent, exactly
 * as before — resolved before first
 * paint, attribute applied at init);
 * DEMO persists nothing and starts at
 * system. Composer only: the
 * terminal, find bar, palette and key
 * fields keep their own setting and
 * this app's own slash-command and
 * @file menus are separate; some
 * engines ignore autocomplete on a
 * textarea entirely, and changing the
 * setting never deletes history
 * already saved; every verb acts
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
  app.indexOf("const AUTOCOMPLETE_MODES"),
  app.indexOf("function parseShellSlash"));

function harness(opts = {}) {
  const state = {
    autocomplete: opts.mode || "system",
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
      sel === "[data-autocomplete-pref]" ? prefBtns : [],
  };
  const make = new Function("state", "toast", "announce",
    "DEMO", "storageSet", "document",
    helperSrc +
    "\nreturn { parseAutocompleteSlash," +
    " autocompleteStatusText, runAutocompleteSlash," +
    " applyAutocomplete, validAutocompletePref };");
  const api = make(state, (msg) => toasts.push(msg),
    () => {}, !!opts.demo,
    (k, v) => stored.push([k, v]), document);
  return { ...api, state, toasts, stored, rootEl,
    prefBtns, composer };
}

test("bare/status/report only report", () => {
  const h = harness();
  for (const arg of ["", "status", "REPORT", "check"]) {
    assert.deepEqual(h.parseAutocompleteSlash(arg),
      { action: "status" }, arg);
  }
});

test("system/on/off and default parse", () => {
  const h = harness();
  for (const arg of ["system", "on", "off"]) {
    assert.deepEqual(h.parseAutocompleteSlash(arg),
      { action: "set", mode: arg }, arg);
  }
  assert.deepEqual(h.parseAutocompleteSlash("default"),
    { action: "set", mode: "system" });
  assert.deepEqual(h.parseAutocompleteSlash("toggle"),
    { action: "toggle" });
  assert.deepEqual(h.parseAutocompleteSlash("cycle"),
    { action: "toggle" });
});

test("unknown arguments refuse unrepeated", () => {
  const h = harness();
  for (const arg of ["frobnicate-secret",
      "sometimes", "off please", "true", "yes"]) {
    const parsed = h.parseAutocompleteSlash(arg);
    assert.match(parsed.error, /Usage: \/autocomplete/,
      arg);
    assert.ok(!parsed.error.includes(arg), arg);
    assert.match(parsed.error, /Nothing was changed/,
      arg);
  }
});

test("hand-edited stored values fall back to system", () => {
  const h = harness();
  assert.equal(h.validAutocompletePref("bogus"), "system");
  assert.equal(h.validAutocompletePref("auto"), "system");
  assert.equal(h.validAutocompletePref("off"), "off");
  assert.equal(h.validAutocompletePref(undefined), "system");
});

test("status names mode and honest limits", () => {
  const h = harness();
  const system = h.autocompleteStatusText(
    { mode: "system" });
  assert.match(system, /Autocomplete is system/);
  assert.match(system, /\(the default\)/);
  assert.match(system, /no autocomplete/);
  assert.match(system, /exactly as before/);
  assert.match(system, /Composer only/);
  assert.match(system, /slash-command/);
  assert.match(system, /does not touch them/);
  assert.match(system, /ignore/);
  assert.match(system, /never deletes/);
  assert.match(system,
    /Stored locally as boc\.autocomplete/);
  const off = h.autocompleteStatusText(
    { mode: "off", demo: true });
  assert.match(off, /Autocomplete is off/);
  assert.match(off, /not to offer or remember/);
  assert.match(off, /DEMO: nothing persists/);
  assert.match(h.autocompleteStatusText(
    { mode: "bogus" }), /Autocomplete is system/);
});

test("status mid-turn: queue and permission named", () => {
  const h = harness();
  const text = h.autocompleteStatusText(
    { mode: "on", turnRunning: true,
      queued: 2, permissionWaiting: true });
  assert.match(text, /A turn is running/);
  assert.match(text, /does not steer or stop it/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /does not answer it/);
  assert.match(h.autocompleteStatusText(
    { mode: "off", queued: 1 }),
    /1 queued prompt is unaffected/);
});

test("runner: status changes and stores nothing", () => {
  const h = harness({ mode: "off",
    turnInFlight: true, queue: [{ text: "x" }] });
  assert.equal(h.runAutocompleteSlash("status"), true);
  assert.equal(h.state.autocomplete, "off");
  assert.equal(h.stored.length, 0);
  assert.match(h.toasts[0], /Autocomplete is off/);
});

test("runner: off sets attribute, syncs, stores", () => {
  const h = harness();
  assert.equal(h.runAutocompleteSlash("off"), true);
  assert.equal(h.state.autocomplete, "off");
  assert.equal(h.rootEl.dataset.autocomplete, "off");
  assert.equal(h.composer.getAttribute("autocomplete"),
    "off");
  assert.equal(h.prefBtns[0].attrs["aria-pressed"],
    "false");
  assert.equal(h.prefBtns[1].attrs["aria-pressed"],
    "false");
  assert.equal(h.prefBtns[2].attrs["aria-pressed"],
    "true");
  assert.deepEqual(h.stored,
    [["boc.autocomplete", "off"]]);
  assert.match(h.toasts[0], /Autocomplete: off/);
  assert.match(h.toasts[0],
    /already typed is unchanged/);
});

test("runner: system removes the attribute", () => {
  const h = harness({ mode: "on" });
  h.applyAutocomplete("on", false);
  assert.equal(h.composer.getAttribute("autocomplete"),
    "on");
  assert.equal(h.runAutocompleteSlash("system"), true);
  assert.equal(h.composer.getAttribute("autocomplete"),
    null);
  assert.match(h.toasts[0], /exactly as before/);
});

test("runner: toggle cycles system, on, off", () => {
  const h = harness();
  assert.equal(h.runAutocompleteSlash("toggle"), true);
  assert.equal(h.state.autocomplete, "on");
  assert.equal(h.runAutocompleteSlash("toggle"), true);
  assert.equal(h.state.autocomplete, "off");
  assert.equal(h.runAutocompleteSlash("toggle"), true);
  assert.equal(h.state.autocomplete, "system");
  assert.equal(h.composer.getAttribute("autocomplete"),
    null);
  assert.deepEqual(h.stored,
    [["boc.autocomplete", "on"],
     ["boc.autocomplete", "off"],
     ["boc.autocomplete", "system"]]);
});

test("runner: already-set named; refusal; DEMO", () => {
  const h = harness({ mode: "off" });
  assert.equal(h.runAutocompleteSlash("off"), true);
  assert.match(h.toasts[0],
    /Already set: autocomplete is off/);
  assert.equal(h.stored.length, 0);
  assert.equal(
    h.runAutocompleteSlash("frobnicate-secret"), false);
  assert.equal(h.state.autocomplete, "off");
  assert.equal(h.stored.length, 0);
  assert.ok(!h.toasts[1].includes("frobnicate-secret"));
  const demo = harness({ demo: true });
  assert.equal(demo.runAutocompleteSlash("off"), true);
  assert.equal(demo.state.autocomplete, "off");
  assert.equal(demo.stored.length, 0);
  assert.match(demo.toasts[0],
    /DEMO: nothing persists/);
});

test("slash, palette, Settings, DEMO wiring", () => {
  assert.match(app, /case "autocomplete": \{/);
  assert.match(app, /runAutocompleteSlash\(rest\)/);
  assert.match(app, /autocomplete: "Composer autocomplete/);
  assert.match(app,
    /"autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /"Autocomplete: " \+ label/);
  assert.match(app,
    /"Autocomplete status \(change nothing\)"/);
  /* Mid-turn path: every verb joins immediately,
   * custom wins, an invalid word keeps its text. */
  assert.match(app, /Round 196: \/autocomplete acts/);
  assert.match(app,
    /parseAutocompleteSlash\(autocompleteMatch\[2\]/);
  /* Persisted validated, DEMO starts at system,
   * resolved before first paint. */
  assert.match(app, /autocomplete: DEMO \? "system"/);
  assert.match(app, /storageGet\("boc\.autocomplete"\)/);
  assert.match(themeInit, /boc\.autocomplete/);
  assert.match(themeInit, /dataset\.autocomplete/);
  assert.match(html, /data-autocomplete-pref="system"/);
  assert.match(html, /data-autocomplete-pref="on"/);
  assert.match(html, /data-autocomplete-pref="off"/);
  assert.match(html,
    /<kbd>\/autocomplete \[status\|system\|on\|off\|toggle\]<\/kbd>/);
  assert.match(i18n,
    /autocompleteGroup: "Composer autocomplete"/);
  assert.match(i18n,
    /autocompleteGroup: "الإكمال التلقائي/);
  assert.match(app, /scene === "autocomplete-slash"/);
  assert.match(shots,
    /"autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=autocomplete-slash/);
  assert.match(checks,
    /autocomplete slash verbs did not fail/);
});
