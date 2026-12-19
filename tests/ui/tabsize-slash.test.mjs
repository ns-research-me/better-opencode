/* Round 193 tab size: line numbers
 * (round 192) numbered transcript code,
 * but a tab character still rendered at
 * the browser's fixed 8 columns, so
 * tab-indented code (Go, Makefiles, much
 * C) sprawled across the transcript, the
 * diff pane and tool output. Now
 * /tabsize [status|2|4|8|toggle], palette
 * entries and Settings -> Appearance
 * share one runner, persisted locally as
 * boc.tabSize (validated, 8 default —
 * the browser width, exactly as before —
 * resolved before first paint); DEMO
 * persists nothing and starts at 8.
 * Display only: the tab characters in the
 * text are never rewritten, so Copy,
 * selection, exports and files keep real
 * tabs; every verb acts mid-turn and
 * beside a permission prompt without
 * answering it. Parser, status text and
 * runner exercised; wiring is static
 * contract; the DEMO scene exercises the
 * real handlers in check-ui.mjs.
 * UI-only: no core/CLI/shell change
 * (shell still uncompiled on this VM —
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
const css = read("ui/styles.css");
const themeInit = read("ui/theme-init.js");
const shots = read("scripts/screenshots.mjs");
const checks = read("scripts/check-ui.mjs");

const helperSrc = app.slice(
  app.indexOf("const TABSIZE_MODES"),
  app.indexOf("function parseShellSlash"));

function harness(opts = {}) {
  const state = {
    tabSize: opts.mode || "8",
    turnInFlight: !!opts.turnInFlight,
    pendingPermission: !!opts.pendingPermission,
    promptQueue: opts.queue || [],
  };
  const toasts = [];
  const stored = [];
  const prefBtns = ["2", "4", "8"].map((pref) => ({
    attrs: {},
    getAttribute: () => pref,
    setAttribute(k, v) { this.attrs[k] = v; },
  }));
  const rootEl = { dataset: {} };
  const document = {
    documentElement: rootEl,
    querySelectorAll: (sel) =>
      sel === "[data-tabsize-pref]" ? prefBtns : [],
  };
  const make = new Function("state", "toast", "announce",
    "DEMO", "storageSet", "document",
    helperSrc +
    "\nreturn { parseTabSizeSlash," +
    " tabSizeStatusText, runTabSizeSlash," +
    " applyTabSize, validTabSizePref };");
  const api = make(state, (msg) => toasts.push(msg),
    () => {}, !!opts.demo,
    (k, v) => stored.push([k, v]), document);
  return { ...api, state, toasts, stored, rootEl,
    prefBtns };
}

test("bare/status/report only report", () => {
  const h = harness();
  for (const arg of ["", "status", "REPORT", "check"]) {
    assert.deepEqual(h.parseTabSizeSlash(arg),
      { action: "status" }, arg);
  }
});

test("2/4/8 and default parse", () => {
  const h = harness();
  for (const arg of ["2", "4", "8"]) {
    assert.deepEqual(h.parseTabSizeSlash(arg),
      { action: "set", mode: arg }, arg);
  }
  assert.deepEqual(h.parseTabSizeSlash("default"),
    { action: "set", mode: "8" });
  assert.deepEqual(h.parseTabSizeSlash("toggle"),
    { action: "toggle" });
  assert.deepEqual(h.parseTabSizeSlash("cycle"),
    { action: "toggle" });
});

test("unknown arguments refuse unrepeated", () => {
  const h = harness();
  for (const arg of ["frobnicate-secret",
      "3", "4 please", "wide", "16"]) {
    const parsed = h.parseTabSizeSlash(arg);
    assert.match(parsed.error, /Usage: \/tabsize/,
      arg);
    assert.ok(!parsed.error.includes(arg), arg);
    assert.match(parsed.error, /Nothing was changed/,
      arg);
  }
});

test("hand-edited stored values fall back to 8", () => {
  const h = harness();
  assert.equal(h.validTabSizePref("bogus"), "8");
  assert.equal(h.validTabSizePref("3"), "8");
  assert.equal(h.validTabSizePref("2"), "2");
  assert.equal(h.validTabSizePref(4), "4");
  assert.equal(h.validTabSizePref(undefined), "8");
});

test("status names width and honest limits", () => {
  const h = harness();
  const eight = h.tabSizeStatusText({ mode: "8" });
  assert.match(eight, /Tab size is 8/);
  assert.match(eight, /\(the default\)/);
  assert.match(eight, /browser width/);
  assert.match(eight, /diff pane and hunk review/);
  assert.match(eight, /tool-card output/);
  assert.match(eight, /never rewritten/);
  assert.match(eight, /next\s+tab stop/);
  assert.match(eight, /Display only/);
  assert.match(eight,
    /Stored locally as boc\.tabSize/);
  const four = h.tabSizeStatusText(
    { mode: "4", demo: true });
  assert.match(four, /Tab size is 4/);
  assert.match(four, /narrower than the browser's 8/);
  assert.match(four, /DEMO: nothing persists/);
  assert.match(h.tabSizeStatusText(
    { mode: "bogus" }), /Tab size is 8/);
});

test("status mid-turn: queue and permission named", () => {
  const h = harness();
  const text = h.tabSizeStatusText(
    { mode: "2", turnRunning: true,
      queued: 2, permissionWaiting: true });
  assert.match(text, /A turn is running/);
  assert.match(text, /does not steer or stop it/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /does not answer it/);
  assert.match(h.tabSizeStatusText(
    { mode: "8", queued: 1 }),
    /1 queued prompt is unaffected/);
});

test("runner: status changes and stores nothing", () => {
  const h = harness({ mode: "4",
    turnInFlight: true, queue: [{ text: "x" }] });
  assert.equal(h.runTabSizeSlash("status"), true);
  assert.equal(h.state.tabSize, "4");
  assert.equal(h.stored.length, 0);
  assert.match(h.toasts[0], /Tab size is 4/);
});

test("runner: 4 syncs buttons, dataset, storage", () => {
  const h = harness();
  assert.equal(h.runTabSizeSlash("4"), true);
  assert.equal(h.state.tabSize, "4");
  assert.equal(h.rootEl.dataset.tabSize, "4");
  assert.equal(h.prefBtns[0].attrs["aria-pressed"],
    "false");
  assert.equal(h.prefBtns[1].attrs["aria-pressed"],
    "true");
  assert.equal(h.prefBtns[2].attrs["aria-pressed"],
    "false");
  assert.deepEqual(h.stored,
    [["boc.tabSize", "4"]]);
  assert.match(h.toasts[0], /Tab size: 4/);
  assert.match(h.toasts[0],
    /Copy and files keep real tabs/);
});

test("runner: toggle cycles 2, 4, 8", () => {
  const h = harness({ mode: "2" });
  assert.equal(h.runTabSizeSlash("toggle"), true);
  assert.equal(h.state.tabSize, "4");
  assert.equal(h.runTabSizeSlash("toggle"), true);
  assert.equal(h.state.tabSize, "8");
  assert.equal(h.runTabSizeSlash("toggle"), true);
  assert.equal(h.state.tabSize, "2");
  assert.deepEqual(h.stored,
    [["boc.tabSize", "4"],
     ["boc.tabSize", "8"],
     ["boc.tabSize", "2"]]);
  assert.match(h.toasts[1], /exactly as before/);
});

test("runner: already-set named, stores nothing", () => {
  const h = harness({ mode: "4" });
  assert.equal(h.runTabSizeSlash("4"), true);
  assert.match(h.toasts[0],
    /Already set: tab size is 4/);
  assert.equal(h.stored.length, 0);
});

test("runner: refusal changes nothing; DEMO stores nothing", () => {
  const h = harness({ mode: "4" });
  assert.equal(
    h.runTabSizeSlash("frobnicate-secret"), false);
  assert.equal(h.state.tabSize, "4");
  assert.equal(h.stored.length, 0);
  assert.ok(!h.toasts[0].includes("frobnicate-secret"));
  const demo = harness({ demo: true });
  assert.equal(demo.runTabSizeSlash("2"), true);
  assert.equal(demo.state.tabSize, "2");
  assert.equal(demo.stored.length, 0);
  assert.match(demo.toasts[0],
    /DEMO: nothing persists/);
});

test("slash, palette, Settings, DEMO wiring", () => {
  assert.match(app, /case "tabsize": \{/);
  assert.match(app, /runTabSizeSlash\(rest\)/);
  assert.match(app, /tabsize: "Tab size/);
  assert.match(app,
    /"linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /"Tab size: " \+ mode/);
  assert.match(app,
    /"Tab size status \(change nothing\)"/);
  /* Mid-turn path: every verb joins immediately,
   * custom wins, an invalid word keeps its text. */
  assert.match(app, /Round 193: \/tabsize acts/);
  assert.match(app,
    /parseTabSizeSlash\(tabsizeMatch\[2\]/);
  /* One CSS rule per width over the code
   * surfaces; 8 is the browser default. */
  assert.match(css,
    /html\[data-tab-size="2"\] \.code-wrap pre/);
  assert.match(css,
    /html\[data-tab-size="4"\] \.diff-line/);
  assert.match(css,
    /html\[data-tab-size="8"\] #composer-input \{ tab-size: 8; \}/);
  /* Persisted validated, DEMO starts at 8,
   * resolved before first paint. */
  assert.match(app, /tabSize: DEMO \? "8"/);
  assert.match(app, /storageGet\("boc\.tabSize"\)/);
  assert.match(themeInit, /boc\.tabSize/);
  assert.match(themeInit, /dataset\.tabSize/);
  assert.match(html, /data-tabsize-pref="2"/);
  assert.match(html, /data-tabsize-pref="4"/);
  assert.match(html, /data-tabsize-pref="8"/);
  assert.match(html,
    /<kbd>\/tabsize \[status\|2\|4\|8\|toggle\]<\/kbd>/);
  assert.match(i18n, /tabSizeGroup: "Tab size"/);
  assert.match(i18n, /tabSizeGroup: "حجم علامة الجدولة"/);
  assert.match(app, /scene === "tabsize-slash"/);
  assert.match(shots,
    /"linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=tabsize-slash/);
  assert.match(checks,
    /tabsize slash verbs did not fail/);
});
