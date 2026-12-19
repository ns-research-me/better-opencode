/* Round 200 reading font family:
 * font size (round 198) sizes the
 * reading text and line height
 * (round 199) spaces its lines, but
 * its face was fixed. Now /font
 * [status|sans|serif|mono|toggle],
 * palette entries and Settings ->
 * Appearance share one runner,
 * persisted locally as
 * boc.readingFont (validated, sans
 * default — the stack the app
 * always had, exactly as before —
 * resolved before first paint);
 * DEMO persists nothing and starts
 * at sans. Reading text only:
 * code, sidebar, top bar, tool
 * cards, diff, terminal, palette
 * and Settings keep their faces;
 * system font stacks only, nothing
 * downloaded; display only,
 * text/Copy/model payload
 * unchanged; every verb acts
 * mid-turn and beside a permission
 * prompt without answering it.
 * Parser, status text and runner
 * exercised; wiring is static
 * contract; the DEMO scene
 * exercises the real handlers and
 * computed font families in
 * check-ui.mjs. UI-only: no
 * core/CLI/shell change (shell
 * still uncompiled on this VM —
 * missing webkit2gtk/gtk).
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
  app.indexOf("const FONT_MODES"),
  app.indexOf("function parseShellSlash"));

function harness(opts = {}) {
  const state = {
    readingFont: opts.mode || "sans",
    turnInFlight: !!opts.turnInFlight,
    pendingPermission: !!opts.pendingPermission,
    promptQueue: opts.queue || [],
  };
  const toasts = [];
  const stored = [];
  const prefBtns = ["sans", "serif",
    "mono"].map((pref) => ({
    attrs: {},
    getAttribute: () => pref,
    setAttribute(k, v) { this.attrs[k] = v; },
  }));
  const rootEl = { dataset: {} };
  const document = {
    documentElement: rootEl,
    querySelectorAll: (sel) =>
      sel === "[data-readingfont-pref]" ? prefBtns : [],
  };
  const make = new Function("state", "toast", "announce",
    "DEMO", "storageSet", "document",
    helperSrc +
    "\nreturn { parseFontSlash," +
    " fontStatusText, runFontSlash," +
    " applyReadingFont, validReadingFontPref };");
  const api = make(state, (msg) => toasts.push(msg),
    () => {}, !!opts.demo,
    (k, v) => stored.push([k, v]), document);
  return { ...api, state, toasts, stored, rootEl,
    prefBtns };
}

test("bare/status/report only report", () => {
  const h = harness();
  for (const arg of ["", "status", "REPORT", "check"]) {
    assert.deepEqual(h.parseFontSlash(arg),
      { action: "status" }, arg);
  }
});

test("faces, aliases and default parse", () => {
  const h = harness();
  for (const arg of ["sans", "serif", "mono"]) {
    assert.deepEqual(h.parseFontSlash(arg),
      { action: "set", mode: arg }, arg);
  }
  assert.deepEqual(h.parseFontSlash("default"),
    { action: "set", mode: "sans" });
  assert.deepEqual(h.parseFontSlash("standard"),
    { action: "set", mode: "sans" });
  assert.deepEqual(h.parseFontSlash("sans-serif"),
    { action: "set", mode: "sans" });
  assert.deepEqual(h.parseFontSlash("monospace"),
    { action: "set", mode: "mono" });
  assert.deepEqual(h.parseFontSlash("toggle"),
    { action: "toggle" });
  assert.deepEqual(h.parseFontSlash("cycle"),
    { action: "toggle" });
});

test("unknown arguments refuse unrepeated", () => {
  const h = harness();
  for (const arg of ["frobnicate-secret",
      "georgia", "serif please", "14", "comic"]) {
    const parsed = h.parseFontSlash(arg);
    assert.match(parsed.error, /Usage: \/font/,
      arg);
    assert.ok(!parsed.error.includes(arg), arg);
    assert.match(parsed.error, /Nothing was changed/,
      arg);
  }
});

test("hand-edited stored values fall back to sans", () => {
  const h = harness();
  assert.equal(h.validReadingFontPref("bogus"),
    "sans");
  assert.equal(h.validReadingFontPref("georgia"),
    "sans");
  assert.equal(h.validReadingFontPref("serif"),
    "serif");
  assert.equal(h.validReadingFontPref(undefined),
    "sans");
});

test("status names face and honest limits", () => {
  const h = harness();
  const sans = h.fontStatusText({ mode: "sans" });
  assert.match(sans, /Font is sans/);
  assert.match(sans, /\(the default\)/);
  assert.match(sans, /exactly as before/);
  assert.match(sans, /Reading text only/);
  assert.match(sans, /keep\s+theirs either way/);
  assert.match(sans, /\/fontsize\s+sizes/);
  assert.match(sans, /\/lineheight\s+spaces/);
  assert.match(sans, /System font stacks only/);
  assert.match(sans, /nothing is downloaded/);
  assert.match(sans, /Display only/);
  assert.match(sans,
    /Stored locally as\s+boc\.readingFont/);
  const serif = h.fontStatusText(
    { mode: "serif", demo: true });
  assert.match(serif, /Font is serif/);
  assert.match(serif, /DEMO: nothing persists/);
  assert.match(h.fontStatusText(
    { mode: "bogus" }), /Font is sans/);
});

test("status mid-turn: queue and permission named", () => {
  const h = harness();
  const text = h.fontStatusText(
    { mode: "mono", turnRunning: true,
      queued: 2, permissionWaiting: true });
  assert.match(text, /A turn is running/);
  assert.match(text, /does not steer or stop it/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /does not answer it/);
  assert.match(h.fontStatusText(
    { mode: "serif", queued: 1 }),
    /1 queued prompt is unaffected/);
});

test("runner: status changes and stores nothing", () => {
  const h = harness({ mode: "serif",
    turnInFlight: true, queue: [{ text: "x" }] });
  assert.equal(h.runFontSlash("status"), true);
  assert.equal(h.state.readingFont, "serif");
  assert.equal(h.stored.length, 0);
  assert.match(h.toasts[0], /Font is serif/);
});

test("runner: serif sets dataset, syncs, stores", () => {
  const h = harness();
  assert.equal(h.runFontSlash("serif"), true);
  assert.equal(h.state.readingFont, "serif");
  assert.equal(h.rootEl.dataset.readingFont, "serif");
  assert.equal(h.prefBtns[0].attrs["aria-pressed"],
    "false");
  assert.equal(h.prefBtns[1].attrs["aria-pressed"],
    "true");
  assert.equal(h.prefBtns[2].attrs["aria-pressed"],
    "false");
  assert.deepEqual(h.stored,
    [["boc.readingFont", "serif"]]);
  assert.match(h.toasts[0], /Font: serif/);
  assert.match(h.toasts[0], /text\s+itself is untouched/);
});

test("runner: sans restores the default text", () => {
  const h = harness({ mode: "mono" });
  assert.equal(h.runFontSlash("sans"), true);
  assert.equal(h.rootEl.dataset.readingFont, "sans");
  assert.match(h.toasts[0], /exactly as before/);
});

test("runner: toggle cycles all three faces", () => {
  const h = harness({ mode: "sans" });
  for (const want of ["serif", "mono", "sans"]) {
    assert.equal(h.runFontSlash("toggle"), true);
    assert.equal(h.state.readingFont, want);
  }
  assert.deepEqual(h.stored,
    [["boc.readingFont", "serif"],
     ["boc.readingFont", "mono"],
     ["boc.readingFont", "sans"]]);
});

test("runner: already-set named; refusal; DEMO", () => {
  const h = harness({ mode: "serif" });
  assert.equal(h.runFontSlash("serif"), true);
  assert.match(h.toasts[0],
    /Already set: font is serif/);
  assert.equal(h.stored.length, 0);
  assert.equal(
    h.runFontSlash("frobnicate-secret"), false);
  assert.equal(h.state.readingFont, "serif");
  assert.equal(h.stored.length, 0);
  assert.ok(!h.toasts[1].includes("frobnicate-secret"));
  const demo = harness({ demo: true });
  assert.equal(demo.runFontSlash("mono"), true);
  assert.equal(demo.state.readingFont, "mono");
  assert.equal(demo.stored.length, 0);
  assert.match(demo.toasts[0],
    /DEMO: nothing persists/);
});

test("slash, palette, Settings, CSS, DEMO wiring", () => {
  assert.match(app, /case "font": \{/);
  assert.match(app, /runFontSlash\(rest\)/);
  assert.match(app, /font: "Reading font/);
  assert.match(app,
    /"lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /"Font: " \+ label/);
  assert.match(app,
    /"Font status \(change nothing\)"/);
  /* Mid-turn path: every verb joins immediately,
   * custom wins, an invalid word keeps its text. */
  assert.match(app, /Round 200: \/font acts/);
  assert.match(app,
    /parseFontSlash\(fontMatch\[2\]/);
  /* Persisted validated, DEMO starts at sans,
   * resolved before first paint. */
  assert.match(app, /readingFont: DEMO \? "sans"/);
  assert.match(app, /storageGet\("boc\.readingFont"\)/);
  assert.match(themeInit, /boc\.readingFont/);
  assert.match(themeInit, /dataset\.readingFont/);
  /* CSS variable: sans is the old stack. */
  assert.match(css, /--reading-font: var\(--sans\);/);
  assert.match(css,
    /html\[data-reading-font="serif"\] \{\n  --reading-font: var\(--serif\);/);
  assert.match(css,
    /html\[data-reading-font="mono"\] \{\n  --reading-font: var\(--mono\);/);
  assert.match(css,
    /\.msg \.body \{[^}]*var\(--reading-font\)/);
  assert.match(css,
    /#composer-input \{[^}]*var\(--reading-font\)/);
  assert.match(html, /data-readingfont-pref="sans"/);
  assert.match(html, /data-readingfont-pref="serif"/);
  assert.match(html, /data-readingfont-pref="mono"/);
  assert.match(html,
    /<kbd>\/font \[status\|sans\|serif\|mono\|toggle\]<\/kbd>/);
  assert.match(i18n,
    /fontGroup: "Reading font"/);
  assert.match(i18n,
    /fontGroup: "خط القراءة"/);
  assert.match(app, /scene === "font-slash"/);
  assert.match(shots,
    /"lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=font-slash/);
  assert.match(checks,
    /font slash verbs did not fail/);
});
