/* Round 203 heading size:
 * transcript Markdown headings
 * rendered at the reading text
 * size at both levels, so the
 * sections of a long reply were
 * separated by weight alone and
 * top-level (#/##) looked no
 * different from sub-level
 * (###/####). Now /headings
 * [status|standard|large|xlarge|
 * toggle], palette entries and
 * Settings -> Appearance share
 * one runner, persisted locally
 * as boc.headings (validated,
 * standard default — both levels
 * 100% of the reading text size,
 * exactly as before — resolved
 * before first paint); DEMO
 * persists nothing and starts at
 * standard. Transcript Markdown
 * headings only: deeper than
 * #### is not rendered as a
 * heading, body text, thinking
 * text, own prompts, composer,
 * sidebar, top bar, tool cards,
 * diff, terminal, palette and
 * Settings keep their sizes,
 * heading margins/weight/face
 * never move; display only,
 * text/Copy/model payload
 * unchanged; every verb acts
 * mid-turn and beside a
 * permission prompt without
 * answering it. Parser, status
 * text and runner exercised;
 * wiring is static contract; the
 * DEMO scene exercises the real
 * handlers and computed heading
 * font sizes in check-ui.mjs.
 * UI-only: no core/CLI/shell
 * change (shell still uncompiled
 * on this VM — missing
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
const css = read("ui/styles.css");
const shots = read("scripts/screenshots.mjs");
const checks = read("scripts/check-ui.mjs");

const helperSrc = app.slice(
  app.indexOf("const HEADING_MODES"),
  app.indexOf("function parseShellSlash"));

function harness(opts = {}) {
  const state = {
    headings: opts.mode || "standard",
    turnInFlight: !!opts.turnInFlight,
    pendingPermission: !!opts.pendingPermission,
    promptQueue: opts.queue || [],
  };
  const toasts = [];
  const stored = [];
  const prefBtns = ["standard", "large",
    "xlarge"].map((pref) => ({
    attrs: {},
    getAttribute: () => pref,
    setAttribute(k, v) { this.attrs[k] = v; },
  }));
  const rootEl = { dataset: {} };
  const document = {
    documentElement: rootEl,
    querySelectorAll: (sel) =>
      sel === "[data-headings-pref]" ? prefBtns : [],
  };
  const make = new Function("state", "toast", "announce",
    "DEMO", "storageSet", "document",
    helperSrc +
    "\nreturn { parseHeadingsSlash," +
    " headingsStatusText, runHeadingsSlash," +
    " applyHeadings, validHeadingsPref };");
  const api = make(state, (msg) => toasts.push(msg),
    () => {}, !!opts.demo,
    (k, v) => stored.push([k, v]), document);
  return { ...api, state, toasts, stored, rootEl,
    prefBtns };
}

test("bare/status/report only report", () => {
  const h = harness();
  for (const arg of ["", "status", "REPORT", "check"]) {
    assert.deepEqual(h.parseHeadingsSlash(arg),
      { action: "status" }, arg);
  }
});

test("scales, aliases and default parse", () => {
  const h = harness();
  for (const arg of ["standard", "large",
      "xlarge"]) {
    assert.deepEqual(h.parseHeadingsSlash(arg),
      { action: "set", mode: arg }, arg);
  }
  assert.deepEqual(h.parseHeadingsSlash("default"),
    { action: "set", mode: "standard" });
  assert.deepEqual(h.parseHeadingsSlash("normal"),
    { action: "set", mode: "standard" });
  assert.deepEqual(h.parseHeadingsSlash("flat"),
    { action: "set", mode: "standard" });
  assert.deepEqual(h.parseHeadingsSlash("xl"),
    { action: "set", mode: "xlarge" });
  assert.deepEqual(h.parseHeadingsSlash("extra-large"),
    { action: "set", mode: "xlarge" });
  assert.deepEqual(h.parseHeadingsSlash("toggle"),
    { action: "toggle" });
  assert.deepEqual(h.parseHeadingsSlash("cycle"),
    { action: "toggle" });
});

test("unknown arguments refuse unrepeated", () => {
  const h = harness();
  for (const arg of ["frobnicate-secret",
      "small", "large please", "150", "double"]) {
    const parsed = h.parseHeadingsSlash(arg);
    assert.match(parsed.error, /Usage: \/headings/,
      arg);
    assert.ok(!parsed.error.includes(arg), arg);
    assert.match(parsed.error, /Nothing was changed/,
      arg);
  }
});

test("hand-edited stored values fall back to standard", () => {
  const h = harness();
  assert.equal(h.validHeadingsPref("bogus"),
    "standard");
  assert.equal(h.validHeadingsPref("small"),
    "standard");
  assert.equal(h.validHeadingsPref("large"),
    "large");
  assert.equal(h.validHeadingsPref(undefined),
    "standard");
});

test("status names scale and honest limits", () => {
  const h = harness();
  const standard = h.headingsStatusText(
    { mode: "standard" });
  assert.match(standard,
    /Headings are standard \(top-level 100%, sub-level 100%\)/);
  assert.match(standard, /\(the default\)/);
  assert.match(standard, /exactly as before/);
  assert.match(standard,
    /Transcript Markdown headings\s+only/);
  assert.match(standard,
    /deeper\s+than #### is not rendered/);
  assert.match(standard,
    /keep\s+their sizes either way/);
  assert.match(standard, /\/fontsize sets/);
  assert.match(standard, /\/paragraph\s+gaps/);
  assert.match(standard,
    /margins, weight and\s+face never move/);
  assert.match(standard, /Display only/);
  assert.match(standard,
    /Stored locally as\s+boc\.headings/);
  const large = h.headingsStatusText(
    { mode: "large", demo: true });
  assert.match(large,
    /Headings are large \(top-level 118%, sub-level 108%\)/);
  assert.match(large, /DEMO: nothing persists/);
  assert.match(h.headingsStatusText(
    { mode: "bogus" }),
    /Headings are standard/);
});

test("status mid-turn: queue and permission named", () => {
  const h = harness();
  const text = h.headingsStatusText(
    { mode: "xlarge", turnRunning: true,
      queued: 2, permissionWaiting: true });
  assert.match(text, /A turn is running/);
  assert.match(text, /does not steer or stop it/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /does not answer it/);
  assert.match(h.headingsStatusText(
    { mode: "large", queued: 1 }),
    /1 queued prompt is unaffected/);
});

test("runner: status changes and stores nothing", () => {
  const h = harness({ mode: "large",
    turnInFlight: true, queue: [{ text: "x" }] });
  assert.equal(h.runHeadingsSlash("status"), true);
  assert.equal(h.state.headings, "large");
  assert.equal(h.stored.length, 0);
  assert.match(h.toasts[0],
    /Headings are large/);
});

test("runner: large sets dataset, syncs, stores", () => {
  const h = harness();
  assert.equal(h.runHeadingsSlash("large"), true);
  assert.equal(h.state.headings, "large");
  assert.equal(h.rootEl.dataset.headings,
    "large");
  assert.equal(h.prefBtns[0].attrs["aria-pressed"],
    "false");
  assert.equal(h.prefBtns[1].attrs["aria-pressed"],
    "true");
  assert.equal(h.prefBtns[2].attrs["aria-pressed"],
    "false");
  assert.deepEqual(h.stored,
    [["boc.headings", "large"]]);
  assert.match(h.toasts[0],
    /Headings: large \(top-level 118%, sub-level 108%\)/);
  assert.match(h.toasts[0],
    /text\s+itself is untouched/);
});

test("runner: standard restores the default text", () => {
  const h = harness({ mode: "xlarge" });
  assert.equal(h.runHeadingsSlash("standard"), true);
  assert.equal(h.rootEl.dataset.headings,
    "standard");
  assert.match(h.toasts[0], /exactly as before/);
});

test("runner: toggle cycles all three scales", () => {
  const h = harness({ mode: "standard" });
  for (const want of ["large", "xlarge",
      "standard"]) {
    assert.equal(h.runHeadingsSlash("toggle"), true);
    assert.equal(h.state.headings, want);
  }
  assert.deepEqual(h.stored,
    [["boc.headings", "large"],
     ["boc.headings", "xlarge"],
     ["boc.headings", "standard"]]);
});

test("runner: already-set named; refusal; DEMO", () => {
  const h = harness({ mode: "large" });
  assert.equal(h.runHeadingsSlash("large"), true);
  assert.match(h.toasts[0],
    /Already set: headings are large/);
  assert.equal(h.stored.length, 0);
  assert.equal(
    h.runHeadingsSlash("frobnicate-secret"), false);
  assert.equal(h.state.headings, "large");
  assert.equal(h.stored.length, 0);
  assert.ok(!h.toasts[1].includes("frobnicate-secret"));
  const demo = harness({ demo: true });
  assert.equal(demo.runHeadingsSlash("xlarge"), true);
  assert.equal(demo.state.headings, "xlarge");
  assert.equal(demo.stored.length, 0);
  assert.match(demo.toasts[0],
    /DEMO: nothing persists/);
});

test("slash, palette, Settings, CSS, DEMO wiring", () => {
  assert.match(app, /case "headings": \{/);
  assert.match(app, /runHeadingsSlash\(rest\)/);
  assert.match(app, /headings: "Heading size/);
  assert.match(app,
    /"paragraph", "codesize", "headings"\]/);
  assert.match(app, /"Headings: " \+ label/);
  assert.match(app,
    /"Headings status \(change nothing\)"/);
  /* Mid-turn path: every verb joins immediately,
   * custom wins, an invalid word keeps its text. */
  assert.match(app, /Round 203: \/headings acts/);
  assert.match(app,
    /parseHeadingsSlash\(headingsMatch\[2\]/);
  assert.match(app,
    /cmd\.name\.toLowerCase\(\) === "headings"/);
  /* Persisted validated, DEMO starts at standard,
   * resolved before first paint. */
  assert.match(app,
    /headings: DEMO \? "standard"/);
  assert.match(app,
    /storageGet\("boc\.headings"\)/);
  assert.match(themeInit, /boc\.headings/);
  assert.match(themeInit, /dataset\.headings/);
  /* CSS variables: standard scales are 1, exactly
   * the old rendering. */
  assert.match(css, /--heading-top-scale: 1;/);
  assert.match(css, /--heading-sub-scale: 1;/);
  assert.match(css,
    /html\[data-headings="large"\] \{\n  --heading-top-scale: 1\.18;\n  --heading-sub-scale: 1\.08;/);
  assert.match(css,
    /html\[data-headings="xlarge"\] \{\n  --heading-top-scale: 1\.35;\n  --heading-sub-scale: 1\.18;/);
  assert.match(css,
    /\.msg \.body h3 \{ font-size: calc\(var\(--msg-font-size\) \* var\(--heading-top-scale\)\); \}/);
  assert.match(css,
    /\.msg \.body h4 \{ font-size: calc\(var\(--msg-font-size\) \* var\(--heading-sub-scale\)\); \}/);
  assert.match(html, /data-headings-pref="standard"/);
  assert.match(html, /data-headings-pref="large"/);
  assert.match(html, /data-headings-pref="xlarge"/);
  assert.match(html,
    /<kbd>\/headings \[status\|standard\|large\|xlarge\|toggle\]<\/kbd>/);
  assert.match(i18n,
    /headingsGroup: "Heading size"/);
  assert.match(i18n,
    /headingsGroup: "حجم العناوين"/);
  assert.match(app, /scene === "headings-slash"/);
  assert.match(shots,
    /"codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=headings-slash/);
  assert.match(checks,
    /headings slash verbs did not fail/);
});
