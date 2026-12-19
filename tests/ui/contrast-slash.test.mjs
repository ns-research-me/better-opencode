/* Round 190 contrast: motion (round 189)
 * made animation a preference, but palette
 * strength was fixed and the OS
 * prefers-contrast setting was ignored, so
 * text could neither be strengthened in
 * this app nor kept standard in this app
 * alone. Now /contrast
 * [status|system|standard|high|toggle],
 * palette entries and Settings ->
 * Appearance share one runner, persisted
 * locally as boc.contrast (validated,
 * system default, resolved before first
 * paint); DEMO persists nothing and starts
 * system. Display only, every verb acts
 * mid-turn and beside a permission prompt
 * without answering it; theme choice, font
 * sizes/layout, terminal-program colours
 * and forced-colors never move. Parser,
 * status text, resolution, runner and the
 * high palettes' contrast ratios exercised
 * for real; wiring is static contract; the
 * DEMO scene exercises the real handler and
 * computed body colour/focus outline in
 * check-ui.mjs. UI-only: no core/CLI/shell
 * change (shell still uncompiled on this
 * VM — missing webkit2gtk/gtk).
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
const themeInit = read("ui/theme-init.js");
const i18n = read("ui/i18n.js");
const shots = read("scripts/screenshots.mjs");
const checks = read("scripts/check-ui.mjs");

const helperSrc = app.slice(
  app.indexOf("const CONTRAST_MODES"),
  app.indexOf("function parseShellSlash"));

function harness(opts = {}) {
  const state = {
    contrastPref: opts.mode || "system",
    turnInFlight: !!opts.turnInFlight,
    pendingPermission: !!opts.pendingPermission,
    promptQueue: opts.queue || [],
  };
  const toasts = [];
  const stored = [];
  const prefBtns = ["system", "standard",
    "high"].map((pref) => ({
    attrs: {},
    getAttribute: () => pref,
    setAttribute(k, v) { this.attrs[k] = v; },
  }));
  const rootEl = { dataset: {} };
  const document = {
    documentElement: rootEl,
    querySelectorAll: (sel) =>
      sel === "[data-contrast-pref]" ? prefBtns : [],
  };
  const window = {
    matchMedia: () => ({
      matches: !!opts.systemMore }),
  };
  const make = new Function("state", "toast", "announce",
    "DEMO", "storageSet", "document", "window",
    helperSrc +
    "\nreturn { parseContrastSlash, contrastStatusText," +
    " runContrastSlash, applyContrastPref," +
    " validContrastPref, contrastIsHigh," +
    " systemPrefersMoreContrast };");
  const api = make(state, (msg) => toasts.push(msg),
    () => {}, !!opts.demo,
    (k, v) => stored.push([k, v]), document, window);
  return { ...api, state, toasts, stored, rootEl,
    prefBtns };
}

test("bare/status/report only report", () => {
  const h = harness();
  for (const arg of ["", "status", "REPORT", "check"]) {
    assert.deepEqual(h.parseContrastSlash(arg),
      { action: "status" }, arg);
  }
});

test("system/standard/high parse, case-insensitively", () => {
  const h = harness();
  for (const arg of ["system", "SYSTEM",
      "default", "os"]) {
    assert.deepEqual(h.parseContrastSlash(arg),
      { action: "set", mode: "system" }, arg);
  }
  for (const arg of ["standard", "STANDARD",
      "normal", "off"]) {
    assert.deepEqual(h.parseContrastSlash(arg),
      { action: "set", mode: "standard" }, arg);
  }
  for (const arg of ["high", "more", "on"]) {
    assert.deepEqual(h.parseContrastSlash(arg),
      { action: "set", mode: "high" }, arg);
  }
  assert.deepEqual(h.parseContrastSlash("toggle"),
    { action: "toggle" });
  assert.deepEqual(h.parseContrastSlash("cycle"),
    { action: "toggle" });
});

test("unknown arguments refuse unrepeated", () => {
  const h = harness();
  for (const arg of ["frobnicate-secret",
      "high please", "medium", "less"]) {
    const parsed = h.parseContrastSlash(arg);
    assert.match(parsed.error, /Usage: \/contrast/, arg);
    assert.ok(!parsed.error.includes(arg), arg);
    assert.match(parsed.error, /Nothing was changed/, arg);
  }
});

test("resolution: high/standard override, system follows OS", () => {
  const h = harness();
  assert.equal(h.contrastIsHigh("high", false), true);
  assert.equal(h.contrastIsHigh("high", true), true);
  assert.equal(h.contrastIsHigh("standard", true), false);
  assert.equal(h.contrastIsHigh("standard", false), false);
  assert.equal(h.contrastIsHigh("system", true), true);
  assert.equal(h.contrastIsHigh("system", false), false);
  /* A hand-edited stored value falls back. */
  assert.equal(h.validContrastPref("bogus"), "system");
  assert.equal(h.contrastIsHigh("bogus", true), true);
  /* The OS ask is read live, not frozen. */
  const osMore = harness({ systemMore: true });
  assert.equal(osMore.systemPrefersMoreContrast(), true);
  const osCalm = harness({ systemMore: false });
  assert.equal(osCalm.systemPrefersMoreContrast(), false);
});

test("status names mode, OS ask and honest limits", () => {
  const h = harness();
  const system = h.contrastStatusText(
    { mode: "system", systemMore: false });
  assert.match(system, /Contrast is system/);
  assert.match(system, /\(the default\)/);
  assert.match(system, /asks for no extra contrast/);
  assert.match(system, /exactly as before/);
  assert.match(system, /currently standard/);
  assert.match(system, /theme choice is separate/);
  assert.match(system, /forced-colors/);
  assert.match(system, /Display only/);
  assert.match(system,
    /Stored locally as boc\.contrast/);
  const systemMore = h.contrastStatusText(
    { mode: "system", systemMore: true });
  assert.match(systemMore,
    /asks for more contrast/);
  assert.match(systemMore, /currently high/);
  const high = h.contrastStatusText(
    { mode: "high", demo: true });
  assert.match(high, /is high/);
  assert.match(high, /whatever the OS/);
  assert.match(high, /DEMO: nothing persists/);
  const standard = h.contrastStatusText(
    { mode: "standard", systemMore: true });
  assert.match(standard, /even if the OS asks/);
  assert.match(standard, /OS setting itself is unchanged/);
  assert.match(standard, /currently standard/);
  assert.match(h.contrastStatusText({ mode: "bogus" }),
    /is system/);
});

test("status mid-turn: queue and permission named", () => {
  const h = harness();
  const text = h.contrastStatusText({ mode: "high",
    turnRunning: true, queued: 2,
    permissionWaiting: true });
  assert.match(text, /A turn is running/);
  assert.match(text, /does not steer or stop it/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /does not answer it/);
  assert.match(h.contrastStatusText(
    { mode: "standard", queued: 1 }),
    /1 queued prompt is unaffected/);
});

test("runner: status changes and stores nothing", () => {
  const h = harness({ mode: "high",
    turnInFlight: true, queue: [{ text: "x" }] });
  assert.equal(h.runContrastSlash("status"), true);
  assert.equal(h.state.contrastPref, "high");
  assert.equal(h.stored.length, 0);
  assert.match(h.toasts[0], /Contrast is high/);
});

test("runner: high syncs buttons, dataset, storage", () => {
  const h = harness();
  assert.equal(h.runContrastSlash("high"), true);
  assert.equal(h.state.contrastPref, "high");
  assert.equal(h.rootEl.dataset.contrast, "high");
  assert.equal(
    h.rootEl.dataset.contrastEffective, "high");
  assert.equal(h.prefBtns[0].attrs["aria-pressed"], "false");
  assert.equal(h.prefBtns[1].attrs["aria-pressed"], "false");
  assert.equal(h.prefBtns[2].attrs["aria-pressed"], "true");
  assert.deepEqual(h.stored,
    [["boc.contrast", "high"]]);
  assert.match(h.toasts[0], /Contrast: high/);
  assert.match(h.toasts[0],
    /Font sizes and layout are unchanged/);
});

test("runner: standard overrides an OS that asks for more", () => {
  const h = harness({ mode: "system",
    systemMore: true });
  assert.equal(h.runContrastSlash("standard"), true);
  assert.equal(
    h.rootEl.dataset.contrastEffective, "standard");
  assert.match(h.toasts[0],
    /even if the OS asks for more contrast/);
  /* And system under that OS resolves high. */
  assert.equal(h.runContrastSlash("system"), true);
  assert.equal(
    h.rootEl.dataset.contrastEffective, "high");
  assert.match(h.toasts[1], /asks for more contrast/);
});

test("runner: toggle cycles system, standard, high", () => {
  const h = harness();
  assert.equal(h.runContrastSlash("toggle"), true);
  assert.equal(h.state.contrastPref, "standard");
  assert.equal(h.runContrastSlash("toggle"), true);
  assert.equal(h.state.contrastPref, "high");
  assert.equal(h.runContrastSlash("toggle"), true);
  assert.equal(h.state.contrastPref, "system");
  assert.deepEqual(h.stored,
    [["boc.contrast", "standard"],
     ["boc.contrast", "high"],
     ["boc.contrast", "system"]]);
});

test("runner: already-set named, stores nothing", () => {
  const h = harness({ mode: "high",
    systemMore: true });
  assert.equal(h.runContrastSlash("high"), true);
  assert.match(h.toasts[0],
    /Already set: contrast is high/);
  assert.equal(h.stored.length, 0);
});

test("runner: refusal changes nothing; DEMO stores nothing", () => {
  const h = harness({ mode: "high" });
  assert.equal(h.runContrastSlash("frobnicate-secret"),
    false);
  assert.equal(h.state.contrastPref, "high");
  assert.equal(h.stored.length, 0);
  assert.ok(!h.toasts[0].includes("frobnicate-secret"));
  const demo = harness({ demo: true });
  assert.equal(demo.runContrastSlash("high"), true);
  assert.equal(demo.state.contrastPref, "high");
  assert.equal(demo.stored.length, 0);
  assert.match(demo.toasts[0], /DEMO: nothing persists/);
});

/* Contrast-ratio maths over the shipped CSS
 * variables: the high palettes must actually
 * be stronger than the standard ones, not
 * merely different. */
function cssVars(selector) {
  const start = css.indexOf(selector + " {");
  assert.ok(start >= 0, selector);
  const block = css.slice(start, css.indexOf("}", start));
  const vars = {};
  for (const m of block.matchAll(
      /(--[a-z0-9-]+):\s*(#[0-9a-f]{6});/gi)) {
    vars[m[1]] = m[2];
  }
  return vars;
}
function luminance(hex) {
  const rgb = [1, 3, 5].map((i) =>
    parseInt(hex.slice(i, i + 2), 16) / 255)
    .map((c) => c <= 0.03928
      ? c / 12.92
      : Math.pow((c + 0.055) / 1.055, 2.4));
  return 0.2126 * rgb[0] + 0.7152 * rgb[1] +
    0.0722 * rgb[2];
}
function ratio(a, b) {
  const [hi, lo] = [luminance(a), luminance(b)]
    .sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

test("CSS: high palettes beat standard ratios, both themes", () => {
  const darkStd = cssVars(":root");
  const lightStd = cssVars(':root[data-theme="light"]');
  const darkHigh = cssVars(
    'html[data-contrast-effective="high"]');
  const lightHigh = cssVars(
    'html[data-theme="light"]' +
    '[data-contrast-effective="high"]');
  for (const [std, high, name] of [
      [darkStd, darkHigh, "dark"],
      [lightStd, lightHigh, "light"]]) {
    for (const v of ["--text", "--muted", "--faint"]) {
      assert.ok(
        ratio(high[v], high["--bg"]) >= 7,
        name + " " + v + " on bg: " +
          ratio(high[v], high["--bg"]).toFixed(2));
      assert.ok(
        ratio(high[v], high["--panel"]) >
          ratio(std[v], std["--panel"]),
        name + " " + v + " stronger than standard");
    }
    assert.ok(ratio(high["--accent"], high["--bg"]) >= 4.5,
      name + " accent");
    assert.ok(ratio(high["--border"], high["--bg"]) >= 3,
      name + " border");
    assert.ok(
      ratio(high["--border"], high["--bg"]) >
        ratio(std["--border"], std["--bg"]),
      name + " border stronger than standard");
    assert.ok(
      ratio(high["--term-text"], high["--term-bg"]) >= 7,
      name + " terminal default text");
  }
  /* Focus outline thickens only when effective high. */
  assert.match(css, /--focus-outline: 2px;/);
  assert.equal(
    (css.match(/--focus-outline: 3px;/g) || []).length, 2);
  assert.match(css,
    /outline: var\(--focus-outline\) solid var\(--accent\)/);
  /* forced-colors still overrides afterwards. */
  assert.ok(css.indexOf("@media (forced-colors: active)") >
    css.indexOf('html[data-contrast-effective="high"]'));
});

test("slash, palette, Settings, DEMO wiring", () => {
  assert.match(app, /case "contrast": \{/);
  assert.match(app, /runContrastSlash\(rest\)/);
  assert.match(app, /contrast: "Contrast/);
  assert.match(app, /"motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /"Contrast: " \+/);
  assert.match(app, /"Contrast status \(change nothing\)"/);
  /* Mid-turn path: every verb joins immediately,
   * custom wins, an invalid word keeps its text. */
  assert.match(app, /Round 190: \/contrast acts/);
  assert.match(app, /parseContrastSlash\(contrastMatch\[2\]/);
  /* Resolved before first paint, validated;
   * OS changes re-resolve live. */
  assert.match(themeInit, /boc\.contrast/);
  assert.match(themeInit, /dataset\.contrast = contrast/);
  assert.match(themeInit, /contrastEffective/);
  assert.match(themeInit, /prefers-contrast: more/);
  assert.match(app, /contrastPref: DEMO \? "system"/);
  assert.match(app, /storageGet\("boc\.contrast"\)/);
  assert.match(app, /contrastQuery\.addEventListener\("change"/);
  assert.match(html, /data-contrast-pref="system"/);
  assert.match(html, /data-contrast-pref="standard"/);
  assert.match(html, /data-contrast-pref="high"/);
  assert.match(html,
    /<kbd>\/contrast \[status\|system\|standard\|high\|toggle\]<\/kbd>/);
  assert.match(i18n, /contrastGroup: "Contrast"/);
  assert.match(i18n, /contrastGroup: "التباين"/);
  assert.match(app, /scene === "contrast-slash"/);
  assert.match(shots, /"motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=contrast-slash/);
  assert.match(checks, /contrast slash verbs did not fail/);
});
