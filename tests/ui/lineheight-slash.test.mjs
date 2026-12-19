/* Round 199 reading line height:
 * font size (round 198) sizes the
 * reading text and density (round
 * 187) respaces the chrome, but the
 * space between lines of a long
 * reply was fixed. Now /lineheight
 * [status|compact|standard|relaxed|
 * toggle], palette entries and
 * Settings -> Appearance share one
 * runner, persisted locally as
 * boc.lineHeight (validated,
 * standard default — 1.65 message
 * line height, 1.55 code/composer,
 * exactly as before — resolved
 * before first paint); DEMO
 * persists nothing and starts at
 * standard. Reading lines only:
 * font sizes, sidebar, top bar,
 * tool cards, diff, terminal,
 * palette and Settings keep their
 * spacing; display only,
 * text/Copy/model payload
 * unchanged; every verb acts
 * mid-turn and beside a permission
 * prompt without answering it.
 * Parser, status text and runner
 * exercised; wiring is static
 * contract; the DEMO scene
 * exercises the real handlers and
 * computed line heights in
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
  app.indexOf("const LINEHEIGHT_MODES"),
  app.indexOf("function parseShellSlash"));

function harness(opts = {}) {
  const state = {
    lineHeight: opts.mode || "standard",
    turnInFlight: !!opts.turnInFlight,
    pendingPermission: !!opts.pendingPermission,
    promptQueue: opts.queue || [],
  };
  const toasts = [];
  const stored = [];
  const prefBtns = ["compact", "standard",
    "relaxed"].map((pref) => ({
    attrs: {},
    getAttribute: () => pref,
    setAttribute(k, v) { this.attrs[k] = v; },
  }));
  const rootEl = { dataset: {} };
  const document = {
    documentElement: rootEl,
    querySelectorAll: (sel) =>
      sel === "[data-lineheight-pref]" ? prefBtns : [],
  };
  const make = new Function("state", "toast", "announce",
    "DEMO", "storageSet", "document",
    helperSrc +
    "\nreturn { parseLineHeightSlash," +
    " lineHeightStatusText, runLineHeightSlash," +
    " applyLineHeight, validLineHeightPref };");
  const api = make(state, (msg) => toasts.push(msg),
    () => {}, !!opts.demo,
    (k, v) => stored.push([k, v]), document);
  return { ...api, state, toasts, stored, rootEl,
    prefBtns };
}

test("bare/status/report only report", () => {
  const h = harness();
  for (const arg of ["", "status", "REPORT", "check"]) {
    assert.deepEqual(h.parseLineHeightSlash(arg),
      { action: "status" }, arg);
  }
});

test("spacings, aliases and default parse", () => {
  const h = harness();
  for (const arg of ["compact", "standard",
      "relaxed"]) {
    assert.deepEqual(h.parseLineHeightSlash(arg),
      { action: "set", mode: arg }, arg);
  }
  assert.deepEqual(h.parseLineHeightSlash("default"),
    { action: "set", mode: "standard" });
  assert.deepEqual(h.parseLineHeightSlash("tight"),
    { action: "set", mode: "compact" });
  assert.deepEqual(h.parseLineHeightSlash("loose"),
    { action: "set", mode: "relaxed" });
  assert.deepEqual(h.parseLineHeightSlash("spacious"),
    { action: "set", mode: "relaxed" });
  assert.deepEqual(h.parseLineHeightSlash("toggle"),
    { action: "toggle" });
  assert.deepEqual(h.parseLineHeightSlash("cycle"),
    { action: "toggle" });
});

test("unknown arguments refuse unrepeated", () => {
  const h = harness();
  for (const arg of ["frobnicate-secret",
      "wide", "relaxed please", "1.8", "double"]) {
    const parsed = h.parseLineHeightSlash(arg);
    assert.match(parsed.error, /Usage: \/lineheight/,
      arg);
    assert.ok(!parsed.error.includes(arg), arg);
    assert.match(parsed.error, /Nothing was changed/,
      arg);
  }
});

test("hand-edited stored values fall back to standard", () => {
  const h = harness();
  assert.equal(h.validLineHeightPref("bogus"),
    "standard");
  assert.equal(h.validLineHeightPref("tight"),
    "standard");
  assert.equal(h.validLineHeightPref("relaxed"),
    "relaxed");
  assert.equal(h.validLineHeightPref(undefined),
    "standard");
});

test("status names spacing and honest limits", () => {
  const h = harness();
  const standard = h.lineHeightStatusText(
    { mode: "standard" });
  assert.match(standard, /Line height is standard/);
  assert.match(standard, /\(1\.65\)/);
  assert.match(standard, /\(the default\)/);
  assert.match(standard, /exactly as before/);
  assert.match(standard, /Reading lines only/);
  assert.match(standard,
    /keep their spacing either way/);
  assert.match(standard, /\/density respaces/);
  assert.match(standard, /\/fontsize sizes/);
  assert.match(standard, /Display only/);
  assert.match(standard, /paragraph margins do not move/);
  assert.match(standard,
    /Stored locally as boc\.lineHeight/);
  const relaxed = h.lineHeightStatusText(
    { mode: "relaxed", demo: true });
  assert.match(relaxed, /Line height is relaxed \(1\.9\)/);
  assert.match(relaxed, /DEMO: nothing persists/);
  assert.match(h.lineHeightStatusText(
    { mode: "bogus" }), /Line height is standard/);
});

test("status mid-turn: queue and permission named", () => {
  const h = harness();
  const text = h.lineHeightStatusText(
    { mode: "compact", turnRunning: true,
      queued: 2, permissionWaiting: true });
  assert.match(text, /A turn is running/);
  assert.match(text, /does not steer or stop it/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /does not answer it/);
  assert.match(h.lineHeightStatusText(
    { mode: "relaxed", queued: 1 }),
    /1 queued prompt is unaffected/);
});

test("runner: status changes and stores nothing", () => {
  const h = harness({ mode: "relaxed",
    turnInFlight: true, queue: [{ text: "x" }] });
  assert.equal(h.runLineHeightSlash("status"), true);
  assert.equal(h.state.lineHeight, "relaxed");
  assert.equal(h.stored.length, 0);
  assert.match(h.toasts[0], /Line height is relaxed/);
});

test("runner: relaxed sets dataset, syncs, stores", () => {
  const h = harness();
  assert.equal(h.runLineHeightSlash("relaxed"), true);
  assert.equal(h.state.lineHeight, "relaxed");
  assert.equal(h.rootEl.dataset.lineHeight, "relaxed");
  assert.equal(h.prefBtns[0].attrs["aria-pressed"],
    "false");
  assert.equal(h.prefBtns[1].attrs["aria-pressed"],
    "false");
  assert.equal(h.prefBtns[2].attrs["aria-pressed"],
    "true");
  assert.deepEqual(h.stored,
    [["boc.lineHeight", "relaxed"]]);
  assert.match(h.toasts[0],
    /Line height: relaxed \(1\.9\)/);
  assert.match(h.toasts[0], /text itself is untouched/);
});

test("runner: standard restores the default text", () => {
  const h = harness({ mode: "compact" });
  assert.equal(h.runLineHeightSlash("standard"), true);
  assert.equal(h.rootEl.dataset.lineHeight, "standard");
  assert.match(h.toasts[0], /exactly as before/);
});

test("runner: toggle cycles all three spacings", () => {
  const h = harness({ mode: "compact" });
  for (const want of ["standard", "relaxed",
      "compact"]) {
    assert.equal(h.runLineHeightSlash("toggle"), true);
    assert.equal(h.state.lineHeight, want);
  }
  assert.deepEqual(h.stored,
    [["boc.lineHeight", "standard"],
     ["boc.lineHeight", "relaxed"],
     ["boc.lineHeight", "compact"]]);
});

test("runner: already-set named; refusal; DEMO", () => {
  const h = harness({ mode: "relaxed" });
  assert.equal(h.runLineHeightSlash("relaxed"), true);
  assert.match(h.toasts[0],
    /Already set: line height is relaxed/);
  assert.equal(h.stored.length, 0);
  assert.equal(
    h.runLineHeightSlash("frobnicate-secret"), false);
  assert.equal(h.state.lineHeight, "relaxed");
  assert.equal(h.stored.length, 0);
  assert.ok(!h.toasts[1].includes("frobnicate-secret"));
  const demo = harness({ demo: true });
  assert.equal(demo.runLineHeightSlash("compact"), true);
  assert.equal(demo.state.lineHeight, "compact");
  assert.equal(demo.stored.length, 0);
  assert.match(demo.toasts[0],
    /DEMO: nothing persists/);
});

test("slash, palette, Settings, CSS, DEMO wiring", () => {
  assert.match(app, /case "lineheight": \{/);
  assert.match(app, /runLineHeightSlash\(rest\)/);
  assert.match(app, /lineheight: "Reading line height/);
  assert.match(app,
    /"fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /"Line height: " \+ label/);
  assert.match(app,
    /"Line height status \(change nothing\)"/);
  /* Mid-turn path: every verb joins immediately,
   * custom wins, an invalid word keeps its text. */
  assert.match(app, /Round 199: \/lineheight acts/);
  assert.match(app,
    /parseLineHeightSlash\(lineHeightMatch\[2\]/);
  /* Persisted validated, DEMO starts at standard,
   * resolved before first paint. */
  assert.match(app, /lineHeight: DEMO \? "standard"/);
  assert.match(app, /storageGet\("boc\.lineHeight"\)/);
  assert.match(themeInit, /boc\.lineHeight/);
  assert.match(themeInit, /dataset\.lineHeight/);
  /* CSS variables: standard is the old spacing. */
  assert.match(css, /--msg-line-height: 1\.65;/);
  assert.match(css, /--code-line-height: 1\.55;/);
  assert.match(css,
    /html\[data-line-height="relaxed"\] \{\n  --msg-line-height: 1\.9;/);
  assert.match(css,
    /\.msg \.body \{[^}]*var\(--msg-line-height\)/);
  assert.match(css,
    /#composer-input \{[^}]*var\(--composer-line-height\)/);
  assert.match(html, /data-lineheight-pref="compact"/);
  assert.match(html, /data-lineheight-pref="standard"/);
  assert.match(html, /data-lineheight-pref="relaxed"/);
  assert.match(html,
    /<kbd>\/lineheight \[status\|compact\|standard\|relaxed\|toggle\]<\/kbd>/);
  assert.match(i18n,
    /lineheightGroup: "Reading line height"/);
  assert.match(i18n,
    /lineheightGroup: "ارتفاع سطر القراءة"/);
  assert.match(app, /scene === "lineheight-slash"/);
  assert.match(shots,
    /"fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=lineheight-slash/);
  assert.match(checks,
    /lineheight slash verbs did not fail/);
});
