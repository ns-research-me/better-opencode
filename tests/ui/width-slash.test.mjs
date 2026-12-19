/* Round 188 transcript width: density (round
 * 187) respaced the interface and zoom (round
 * 184) scaled it, but the centred reading
 * column — messages, tool cards, composer,
 * find/task bars — was fixed at 820px: on a
 * large monitor code-heavy replies wrapped far
 * short of the pane, with no shorter line for
 * plain reading either. Now /width
 * [status|narrow|standard|wide|full|toggle],
 * palette entries and Settings -> Appearance
 * share one runner, persisted locally as
 * boc.transcriptWidth (validated, standard
 * default, resolved before first paint); DEMO
 * persists nothing and starts standard.
 * Display only, every verb acts mid-turn and
 * beside a permission prompt without answering
 * it; font sizes, spacing and the sidebar/
 * diff/terminal/dialog widths never move.
 * Parser, status text and runner exercised for
 * real; wiring and the CSS column variable are
 * static contract; the DEMO scene exercises
 * the real handler and the computed composer
 * column in check-ui.mjs. UI-only: no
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
const css = read("ui/styles.css");
const themeInit = read("ui/theme-init.js");
const i18n = read("ui/i18n.js");
const shots = read("scripts/screenshots.mjs");
const checks = read("scripts/check-ui.mjs");

const helperSrc = app.slice(
  app.indexOf("const WIDTH_MODES"),
  app.indexOf("function parseShellSlash"));

function harness(opts = {}) {
  const state = {
    columnWidth: opts.mode || "standard",
    turnInFlight: !!opts.turnInFlight,
    pendingPermission: !!opts.pendingPermission,
    promptQueue: opts.queue || [],
  };
  const toasts = [];
  const stored = [];
  const prefBtns = ["narrow", "standard",
    "wide", "full"].map((pref) => ({
    attrs: {},
    getAttribute: () => pref,
    setAttribute(k, v) { this.attrs[k] = v; },
  }));
  const rootEl = { dataset: {} };
  const document = {
    documentElement: rootEl,
    querySelectorAll: (sel) =>
      sel === "[data-width-pref]" ? prefBtns : [],
  };
  const make = new Function("state", "toast", "announce",
    "DEMO", "storageSet", "document",
    helperSrc +
    "\nreturn { parseWidthSlash, widthStatusText," +
    " runWidthSlash, applyColumnWidth," +
    " validColumnWidth };");
  const api = make(state, (msg) => toasts.push(msg),
    () => {}, !!opts.demo,
    (k, v) => stored.push([k, v]), document);
  return { ...api, state, toasts, stored, rootEl,
    prefBtns };
}

test("bare/status/report only report", () => {
  const h = harness();
  for (const arg of ["", "status", "REPORT", "check"]) {
    assert.deepEqual(h.parseWidthSlash(arg),
      { action: "status" }, arg);
  }
});

test("narrow/standard/wide/full parse, case-insensitively", () => {
  const h = harness();
  assert.deepEqual(h.parseWidthSlash("narrow"),
    { action: "set", mode: "narrow" });
  for (const arg of ["standard", "STANDARD",
      "normal", "default"]) {
    assert.deepEqual(h.parseWidthSlash(arg),
      { action: "set", mode: "standard" }, arg);
  }
  assert.deepEqual(h.parseWidthSlash("WIDE"),
    { action: "set", mode: "wide" });
  assert.deepEqual(h.parseWidthSlash("full"),
    { action: "set", mode: "full" });
  assert.deepEqual(h.parseWidthSlash("toggle"),
    { action: "toggle" });
  assert.deepEqual(h.parseWidthSlash("cycle"),
    { action: "toggle" });
});

test("unknown arguments refuse unrepeated", () => {
  const h = harness();
  for (const arg of ["frobnicate-secret",
      "wide please", "900", "medium"]) {
    const parsed = h.parseWidthSlash(arg);
    assert.match(parsed.error, /Usage: \/width/, arg);
    assert.ok(!parsed.error.includes(arg), arg);
    assert.match(parsed.error, /Nothing was changed/, arg);
  }
});

test("status names width, scope and honest limits", () => {
  const h = harness();
  const standard = h.widthStatusText(
    { mode: "standard" });
  assert.match(standard, /Transcript width is standard/);
  assert.match(standard, /\(the default\)/);
  assert.match(standard, /820px column the app always had/);
  assert.match(standard, /capped by the pane/);
  assert.match(standard, /sidebar, diff pane, terminal/);
  assert.match(standard, /Display only/);
  assert.match(standard,
    /Stored locally as boc\.transcriptWidth/);
  const narrow = h.widthStatusText(
    { mode: "narrow", demo: true });
  assert.match(narrow, /is narrow/);
  assert.match(narrow, /640px column/);
  assert.match(narrow, /DEMO: nothing persists/);
  const wide = h.widthStatusText({ mode: "wide" });
  assert.match(wide, /1100px column/);
  const full = h.widthStatusText({ mode: "full" });
  assert.match(full, /use the whole pane/);
  assert.match(full, /side padding kept/);
  /* A hand-edited stored value falls back. */
  assert.equal(h.validColumnWidth("bogus"), "standard");
  assert.match(h.widthStatusText({ mode: "bogus" }),
    /is standard/);
});

test("status mid-turn: queue and permission named", () => {
  const h = harness();
  const text = h.widthStatusText({ mode: "wide",
    turnRunning: true, queued: 2,
    permissionWaiting: true });
  assert.match(text, /A turn is running/);
  assert.match(text, /does not steer or stop it/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /does not answer it/);
  assert.match(h.widthStatusText(
    { mode: "full", queued: 1 }),
    /1 queued prompt is unaffected/);
});

test("runner: status changes and stores nothing", () => {
  const h = harness({ mode: "full",
    turnInFlight: true, queue: [{ text: "x" }] });
  assert.equal(h.runWidthSlash("status"), true);
  assert.equal(h.state.columnWidth, "full");
  assert.equal(h.stored.length, 0);
  assert.match(h.toasts[0],
    /Transcript width is full/);
});

test("runner: narrow syncs buttons, dataset, storage", () => {
  const h = harness();
  assert.equal(h.runWidthSlash("narrow"), true);
  assert.equal(h.state.columnWidth, "narrow");
  assert.equal(h.rootEl.dataset.columnWidth, "narrow");
  assert.equal(h.prefBtns[0].attrs["aria-pressed"], "true");
  assert.equal(h.prefBtns[1].attrs["aria-pressed"], "false");
  assert.equal(h.prefBtns[2].attrs["aria-pressed"], "false");
  assert.equal(h.prefBtns[3].attrs["aria-pressed"], "false");
  assert.deepEqual(h.stored,
    [["boc.transcriptWidth", "narrow"]]);
  assert.match(h.toasts[0],
    /Transcript width: narrow/);
  assert.match(h.toasts[0],
    /Font sizes and spacing are unchanged/);
});

test("runner: toggle cycles narrow, standard, wide, full", () => {
  const h = harness({ mode: "narrow" });
  assert.equal(h.runWidthSlash("toggle"), true);
  assert.equal(h.state.columnWidth, "standard");
  assert.equal(h.runWidthSlash("toggle"), true);
  assert.equal(h.state.columnWidth, "wide");
  assert.equal(h.runWidthSlash("toggle"), true);
  assert.equal(h.state.columnWidth, "full");
  assert.equal(h.runWidthSlash("toggle"), true);
  assert.equal(h.state.columnWidth, "narrow");
  assert.deepEqual(h.stored,
    [["boc.transcriptWidth", "standard"],
     ["boc.transcriptWidth", "wide"],
     ["boc.transcriptWidth", "full"],
     ["boc.transcriptWidth", "narrow"]]);
});

test("runner: already-set named, stores nothing", () => {
  const h = harness({ mode: "wide" });
  assert.equal(h.runWidthSlash("wide"), true);
  assert.match(h.toasts[0],
    /Already set: transcript width is wide/);
  assert.equal(h.stored.length, 0);
});

test("runner: refusal changes nothing; DEMO stores nothing", () => {
  const h = harness({ mode: "full" });
  assert.equal(h.runWidthSlash("frobnicate-secret"),
    false);
  assert.equal(h.state.columnWidth, "full");
  assert.equal(h.stored.length, 0);
  assert.ok(!h.toasts[0].includes("frobnicate-secret"));
  const demo = harness({ demo: true });
  assert.equal(demo.runWidthSlash("wide"), true);
  assert.equal(demo.state.columnWidth, "wide");
  assert.equal(demo.stored.length, 0);
  assert.match(demo.toasts[0], /DEMO: nothing persists/);
});

test("CSS: column variable swaps, standard is the old column", () => {
  /* Standard equals the pre-round-188 820px
   * literal; narrow/wide/full only resize the
   * column. Round 197: tool rows span the full
   * column (the 30px avatar indent is gone). */
  assert.match(css, /--column-width: 820px;/);
  assert.match(css,
    /html\[data-column-width="narrow"\] \{[^}]*--column-width: 640px;/s);
  assert.match(css,
    /html\[data-column-width="wide"\] \{[^}]*--column-width: 1100px;/s);
  assert.match(css,
    /html\[data-column-width="full"\] \{[^}]*--column-width: 100%;/s);
  assert.match(css,
    /\.msg, \.tool-card, #activity \{ max-width: var\(--column-width\)/);
  assert.match(css,
    /\.tool-card \{ max-width: var\(--column-width\); border:/);
  assert.match(css,
    /\.composer-box \{ max-width: var\(--column-width\)/);
  assert.ok(!css.includes("max-width: 820px"));
  /* Resolved before first paint, validated. */
  assert.match(themeInit, /boc\.transcriptWidth/);
  assert.match(themeInit, /dataset\.columnWidth = columnWidth/);
  /* State init: validated storage, DEMO standard. */
  assert.match(app, /columnWidth: DEMO \? "standard"/);
  assert.match(app, /storageGet\("boc\.transcriptWidth"\)/);
});

test("slash, palette, Settings, DEMO wiring", () => {
  assert.match(app, /case "width": \{/);
  assert.match(app, /runWidthSlash\(rest\)/);
  assert.match(app, /width: "Transcript width/);
  assert.match(app, /"density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /"Transcript width: " \+/);
  assert.match(app, /"Width status \(change nothing\)"/);
  /* Mid-turn path: every verb joins immediately,
   * custom wins, an invalid word keeps its text. */
  assert.match(app, /Round 188: \/width acts/);
  assert.match(app, /parseWidthSlash\(widthMatch\[2\]/);
  assert.match(html, /data-width-pref="narrow"/);
  assert.match(html, /data-width-pref="standard"/);
  assert.match(html, /data-width-pref="wide"/);
  assert.match(html, /data-width-pref="full"/);
  assert.match(html,
    /<kbd>\/width \[status\|narrow\|standard\|wide\|full\|toggle\]<\/kbd>/);
  assert.match(i18n, /widthGroup: "Transcript width"/);
  assert.match(i18n, /widthGroup: "عرض النص"/);
  assert.match(app, /scene === "width-slash"/);
  assert.match(shots, /"density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=width-slash/);
  assert.match(checks, /width slash verbs did not fail/);
});
