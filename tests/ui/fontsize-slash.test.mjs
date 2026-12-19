/* Round 198 reading font size: zoom
 * (round 184) scales the whole
 * interface and density (round 187)
 * only respaces it, so reading a long
 * reply larger meant enlarging the
 * sidebar and every control with it.
 * Now /fontsize
 * [status|small|standard|large|
 * xlarge|toggle], palette entries and
 * Settings -> Appearance share one
 * runner, persisted locally as
 * boc.fontSize (validated, standard
 * default — 14px message/composer
 * text, 12.5px code, exactly as
 * before — resolved before first
 * paint); DEMO persists nothing and
 * starts at standard. Reading text
 * only: sidebar, top bar, tool cards,
 * diff, terminal, palette and
 * Settings keep their sizes; display
 * only, text/Copy/model payload
 * unchanged; every verb acts mid-turn
 * and beside a permission prompt
 * without answering it. Parser,
 * status text and runner exercised;
 * wiring is static contract; the DEMO
 * scene exercises the real handlers
 * and computed sizes in check-ui.mjs.
 * UI-only: no core/CLI/shell change
 * (shell still uncompiled on this VM
 * — missing webkit2gtk/gtk).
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
const css = read("ui/styles.css");
const shots = read("scripts/screenshots.mjs");
const checks = read("scripts/check-ui.mjs");

const helperSrc = app.slice(
  app.indexOf("const FONTSIZE_MODES"),
  app.indexOf("function parseShellSlash"));

function harness(opts = {}) {
  const state = {
    fontSize: opts.mode || "standard",
    turnInFlight: !!opts.turnInFlight,
    pendingPermission: !!opts.pendingPermission,
    promptQueue: opts.queue || [],
  };
  const toasts = [];
  const stored = [];
  const prefBtns = ["small", "standard", "large",
    "xlarge"].map((pref) => ({
    attrs: {},
    getAttribute: () => pref,
    setAttribute(k, v) { this.attrs[k] = v; },
  }));
  const rootEl = { dataset: {} };
  const document = {
    documentElement: rootEl,
    querySelectorAll: (sel) =>
      sel === "[data-fontsize-pref]" ? prefBtns : [],
  };
  const make = new Function("state", "toast", "announce",
    "DEMO", "storageSet", "document",
    helperSrc +
    "\nreturn { parseFontSizeSlash," +
    " fontSizeStatusText, runFontSizeSlash," +
    " applyFontSize, validFontSizePref };" );
  const api = make(state, (msg) => toasts.push(msg),
    () => {}, !!opts.demo,
    (k, v) => stored.push([k, v]), document);
  return { ...api, state, toasts, stored, rootEl,
    prefBtns };
}

test("bare/status/report only report", () => {
  const h = harness();
  for (const arg of ["", "status", "REPORT", "check"]) {
    assert.deepEqual(h.parseFontSizeSlash(arg),
      { action: "status" }, arg);
  }
});

test("sizes, aliases and default parse", () => {
  const h = harness();
  for (const arg of ["small", "standard", "large",
      "xlarge"]) {
    assert.deepEqual(h.parseFontSizeSlash(arg),
      { action: "set", mode: arg }, arg);
  }
  assert.deepEqual(h.parseFontSizeSlash("default"),
    { action: "set", mode: "standard" });
  assert.deepEqual(h.parseFontSizeSlash("xl"),
    { action: "set", mode: "xlarge" });
  assert.deepEqual(h.parseFontSizeSlash("extra-large"),
    { action: "set", mode: "xlarge" });
  assert.deepEqual(h.parseFontSizeSlash("toggle"),
    { action: "toggle" });
  assert.deepEqual(h.parseFontSizeSlash("cycle"),
    { action: "toggle" });
});

test("unknown arguments refuse unrepeated", () => {
  const h = harness();
  for (const arg of ["frobnicate-secret",
      "huge", "large please", "16", "16px"]) {
    const parsed = h.parseFontSizeSlash(arg);
    assert.match(parsed.error, /Usage: \/fontsize/,
      arg);
    assert.ok(!parsed.error.includes(arg), arg);
    assert.match(parsed.error, /Nothing was changed/,
      arg);
  }
});

test("hand-edited stored values fall back to standard", () => {
  const h = harness();
  assert.equal(h.validFontSizePref("bogus"), "standard");
  assert.equal(h.validFontSizePref("xl"), "standard");
  assert.equal(h.validFontSizePref("large"), "large");
  assert.equal(h.validFontSizePref(undefined),
    "standard");
});

test("status names size and honest limits", () => {
  const h = harness();
  const standard = h.fontSizeStatusText(
    { mode: "standard" });
  assert.match(standard, /Font size is standard/);
  assert.match(standard, /\(14px\)/);
  assert.match(standard, /\(the default\)/);
  assert.match(standard, /exactly as before/);
  assert.match(standard, /Reading text only/);
  assert.match(standard, /keep their sizes either way/);
  assert.match(standard, /\/zoom scales/);
  assert.match(standard, /Display only/);
  assert.match(standard,
    /Stored locally as boc\.fontSize/);
  const large = h.fontSizeStatusText(
    { mode: "large", demo: true });
  assert.match(large, /Font size is large \(15\.5px\)/);
  assert.match(large, /DEMO: nothing persists/);
  assert.match(h.fontSizeStatusText(
    { mode: "bogus" }), /Font size is standard/);
});

test("status mid-turn: queue and permission named", () => {
  const h = harness();
  const text = h.fontSizeStatusText(
    { mode: "xlarge", turnRunning: true,
      queued: 2, permissionWaiting: true });
  assert.match(text, /A turn is running/);
  assert.match(text, /does not steer or stop it/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /does not answer it/);
  assert.match(h.fontSizeStatusText(
    { mode: "small", queued: 1 }),
    /1 queued prompt is unaffected/);
});

test("runner: status changes and stores nothing", () => {
  const h = harness({ mode: "large",
    turnInFlight: true, queue: [{ text: "x" }] });
  assert.equal(h.runFontSizeSlash("status"), true);
  assert.equal(h.state.fontSize, "large");
  assert.equal(h.stored.length, 0);
  assert.match(h.toasts[0], /Font size is large/);
});

test("runner: large sets dataset, syncs, stores", () => {
  const h = harness();
  assert.equal(h.runFontSizeSlash("large"), true);
  assert.equal(h.state.fontSize, "large");
  assert.equal(h.rootEl.dataset.fontSize, "large");
  assert.equal(h.prefBtns[0].attrs["aria-pressed"],
    "false");
  assert.equal(h.prefBtns[1].attrs["aria-pressed"],
    "false");
  assert.equal(h.prefBtns[2].attrs["aria-pressed"],
    "true");
  assert.equal(h.prefBtns[3].attrs["aria-pressed"],
    "false");
  assert.deepEqual(h.stored,
    [["boc.fontSize", "large"]]);
  assert.match(h.toasts[0], /Font size: large \(15\.5px\)/);
  assert.match(h.toasts[0], /text itself is untouched/);
});

test("runner: standard restores the default text", () => {
  const h = harness({ mode: "xlarge" });
  assert.equal(h.runFontSizeSlash("standard"), true);
  assert.equal(h.rootEl.dataset.fontSize, "standard");
  assert.match(h.toasts[0], /exactly as before/);
});

test("runner: toggle cycles all four sizes", () => {
  const h = harness({ mode: "small" });
  for (const want of ["standard", "large", "xlarge",
      "small"]) {
    assert.equal(h.runFontSizeSlash("toggle"), true);
    assert.equal(h.state.fontSize, want);
  }
  assert.deepEqual(h.stored,
    [["boc.fontSize", "standard"],
     ["boc.fontSize", "large"],
     ["boc.fontSize", "xlarge"],
     ["boc.fontSize", "small"]]);
});

test("runner: already-set named; refusal; DEMO", () => {
  const h = harness({ mode: "large" });
  assert.equal(h.runFontSizeSlash("large"), true);
  assert.match(h.toasts[0],
    /Already set: font size is large/);
  assert.equal(h.stored.length, 0);
  assert.equal(
    h.runFontSizeSlash("frobnicate-secret"), false);
  assert.equal(h.state.fontSize, "large");
  assert.equal(h.stored.length, 0);
  assert.ok(!h.toasts[1].includes("frobnicate-secret"));
  const demo = harness({ demo: true });
  assert.equal(demo.runFontSizeSlash("xlarge"), true);
  assert.equal(demo.state.fontSize, "xlarge");
  assert.equal(demo.stored.length, 0);
  assert.match(demo.toasts[0],
    /DEMO: nothing persists/);
});

test("slash, palette, Settings, CSS, DEMO wiring", () => {
  assert.match(app, /case "fontsize": \{/);
  assert.match(app, /runFontSizeSlash\(rest\)/);
  assert.match(app, /fontsize: "Reading font size/);
  assert.match(app,
    /"autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /"Font size: " \+ label/);
  assert.match(app,
    /"Font size status \(change nothing\)"/);
  /* Mid-turn path: every verb joins immediately,
   * custom wins, an invalid word keeps its text. */
  assert.match(app, /Round 198: \/fontsize acts/);
  assert.match(app,
    /parseFontSizeSlash\(fontSizeMatch\[2\]/);
  /* Persisted validated, DEMO starts at standard,
   * resolved before first paint. */
  assert.match(app, /fontSize: DEMO \? "standard"/);
  assert.match(app, /storageGet\("boc\.fontSize"\)/);
  assert.match(themeInit, /boc\.fontSize/);
  assert.match(themeInit, /dataset\.fontSize/);
  /* CSS variables: standard is the old sizes. */
  assert.match(css, /--msg-font-size: 14px;/);
  assert.match(css, /--code-font-size: 12\.5px;/);
  assert.match(css,
    /html\[data-font-size="xlarge"\] \{\n  --msg-font-size: 17px;/);
  assert.match(css,
    /\.msg \.body \{[^}]*var\(--msg-font-size\)/);
  assert.match(css,
    /#composer-input \{[^}]*var\(--msg-font-size\)/);
  assert.match(html, /data-fontsize-pref="small"/);
  assert.match(html, /data-fontsize-pref="standard"/);
  assert.match(html, /data-fontsize-pref="large"/);
  assert.match(html, /data-fontsize-pref="xlarge"/);
  assert.match(html,
    /<kbd>\/fontsize \[status\|small\|standard\|large\|xlarge\|toggle\]<\/kbd>/);
  assert.match(i18n,
    /fontsizeGroup: "Reading font size"/);
  assert.match(i18n,
    /fontsizeGroup: "حجم خط القراءة"/);
  assert.match(app, /scene === "fontsize-slash"/);
  assert.match(shots,
    /"autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=fontsize-slash/);
  assert.match(checks,
    /fontsize slash verbs did not fail/);
});
