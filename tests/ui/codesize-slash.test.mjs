/* Round 202 code size: reading
 * font size (round 198) sizes the
 * reading text and the base code
 * size together, so code could
 * not be made larger or smaller
 * on its own. Now /codesize
 * [status|small|standard|large|
 * xlarge|toggle], palette
 * entries and Settings ->
 * Appearance share one runner,
 * persisted locally as
 * boc.codeSize (validated,
 * standard default — 100% of the
 * base size, exactly as before —
 * resolved before first paint);
 * DEMO persists nothing and
 * starts at standard. Transcript
 * code blocks, inline code and
 * the line-number gutter only:
 * reading text, thinking text,
 * composer, sidebar, top bar,
 * tool cards, diff, terminal,
 * palette and Settings keep their
 * sizes; display only, code/Copy/
 * model payload unchanged; every
 * verb acts mid-turn and beside a
 * permission prompt without
 * answering it. Parser, status
 * text and runner exercised;
 * wiring is static contract; the
 * DEMO scene exercises the real
 * handlers and computed code font
 * sizes in check-ui.mjs. UI-only:
 * no core/CLI/shell change (shell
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
  app.indexOf("const CODE_SIZE_MODES"),
  app.indexOf("function parseShellSlash"));

function harness(opts = {}) {
  const state = {
    codeSize: opts.mode || "standard",
    turnInFlight: !!opts.turnInFlight,
    pendingPermission: !!opts.pendingPermission,
    promptQueue: opts.queue || [],
  };
  const toasts = [];
  const stored = [];
  const prefBtns = ["small", "standard",
    "large", "xlarge"].map((pref) => ({
    attrs: {},
    getAttribute: () => pref,
    setAttribute(k, v) { this.attrs[k] = v; },
  }));
  const rootEl = { dataset: {} };
  const document = {
    documentElement: rootEl,
    querySelectorAll: (sel) =>
      sel === "[data-codesize-pref]" ? prefBtns : [],
  };
  const make = new Function("state", "toast", "announce",
    "DEMO", "storageSet", "document",
    helperSrc +
    "\nreturn { parseCodeSizeSlash," +
    " codeSizeStatusText, runCodeSizeSlash," +
    " applyCodeSize, validCodeSizePref };");
  const api = make(state, (msg) => toasts.push(msg),
    () => {}, !!opts.demo,
    (k, v) => stored.push([k, v]), document);
  return { ...api, state, toasts, stored, rootEl,
    prefBtns };
}

test("bare/status/report only report", () => {
  const h = harness();
  for (const arg of ["", "status", "REPORT", "check"]) {
    assert.deepEqual(h.parseCodeSizeSlash(arg),
      { action: "status" }, arg);
  }
});

test("scales, aliases and default parse", () => {
  const h = harness();
  for (const arg of ["small", "standard", "large",
      "xlarge"]) {
    assert.deepEqual(h.parseCodeSizeSlash(arg),
      { action: "set", mode: arg }, arg);
  }
  assert.deepEqual(h.parseCodeSizeSlash("default"),
    { action: "set", mode: "standard" });
  assert.deepEqual(h.parseCodeSizeSlash("normal"),
    { action: "set", mode: "standard" });
  assert.deepEqual(h.parseCodeSizeSlash("xl"),
    { action: "set", mode: "xlarge" });
  assert.deepEqual(h.parseCodeSizeSlash("extra-large"),
    { action: "set", mode: "xlarge" });
  assert.deepEqual(h.parseCodeSizeSlash("toggle"),
    { action: "toggle" });
  assert.deepEqual(h.parseCodeSizeSlash("cycle"),
    { action: "toggle" });
});

test("unknown arguments refuse unrepeated", () => {
  const h = harness();
  for (const arg of ["frobnicate-secret",
      "huge", "large please", "150", "double"]) {
    const parsed = h.parseCodeSizeSlash(arg);
    assert.match(parsed.error, /Usage: \/codesize/,
      arg);
    assert.ok(!parsed.error.includes(arg), arg);
    assert.match(parsed.error, /Nothing was changed/,
      arg);
  }
});

test("hand-edited stored values fall back to standard", () => {
  const h = harness();
  assert.equal(h.validCodeSizePref("bogus"),
    "standard");
  assert.equal(h.validCodeSizePref("huge"),
    "standard");
  assert.equal(h.validCodeSizePref("large"),
    "large");
  assert.equal(h.validCodeSizePref(undefined),
    "standard");
});

test("status names scale and honest limits", () => {
  const h = harness();
  const standard = h.codeSizeStatusText(
    { mode: "standard" });
  assert.match(standard,
    /Code size is standard \(100%\)/);
  assert.match(standard, /\(the default\)/);
  assert.match(standard, /exactly as before/);
  assert.match(standard,
    /Transcript code\s+only/);
  assert.match(standard,
    /keep their sizes either way/);
  assert.match(standard, /\/fontsize\s+sets/);
  assert.match(standard, /\/zoom scales/);
  assert.match(standard, /Display only/);
  assert.match(standard,
    /Stored locally as\s+boc\.codeSize/);
  const large = h.codeSizeStatusText(
    { mode: "large", demo: true });
  assert.match(large,
    /Code size is large \(112%\)/);
  assert.match(large, /DEMO: nothing persists/);
  assert.match(h.codeSizeStatusText(
    { mode: "bogus" }),
    /Code size is standard/);
});

test("status mid-turn: queue and permission named", () => {
  const h = harness();
  const text = h.codeSizeStatusText(
    { mode: "small", turnRunning: true,
      queued: 2, permissionWaiting: true });
  assert.match(text, /A turn is running/);
  assert.match(text, /does not steer or stop it/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /does not answer it/);
  assert.match(h.codeSizeStatusText(
    { mode: "large", queued: 1 }),
    /1 queued prompt is unaffected/);
});

test("runner: status changes and stores nothing", () => {
  const h = harness({ mode: "large",
    turnInFlight: true, queue: [{ text: "x" }] });
  assert.equal(h.runCodeSizeSlash("status"), true);
  assert.equal(h.state.codeSize, "large");
  assert.equal(h.stored.length, 0);
  assert.match(h.toasts[0],
    /Code size is large/);
});

test("runner: large sets dataset, syncs, stores", () => {
  const h = harness();
  assert.equal(h.runCodeSizeSlash("large"), true);
  assert.equal(h.state.codeSize, "large");
  assert.equal(h.rootEl.dataset.codeSize,
    "large");
  assert.equal(h.prefBtns[0].attrs["aria-pressed"],
    "false");
  assert.equal(h.prefBtns[1].attrs["aria-pressed"],
    "false");
  assert.equal(h.prefBtns[2].attrs["aria-pressed"],
    "true");
  assert.equal(h.prefBtns[3].attrs["aria-pressed"],
    "false");
  assert.deepEqual(h.stored,
    [["boc.codeSize", "large"]]);
  assert.match(h.toasts[0],
    /Code size: large \(112%\)/);
  assert.match(h.toasts[0],
    /code\s+itself is untouched/);
});

test("runner: standard restores the default text", () => {
  const h = harness({ mode: "small" });
  assert.equal(h.runCodeSizeSlash("standard"), true);
  assert.equal(h.rootEl.dataset.codeSize,
    "standard");
  assert.match(h.toasts[0], /exactly as before/);
});

test("runner: toggle cycles all four scales", () => {
  const h = harness({ mode: "standard" });
  for (const want of ["large", "xlarge", "small",
      "standard"]) {
    assert.equal(h.runCodeSizeSlash("toggle"), true);
    assert.equal(h.state.codeSize, want);
  }
  assert.deepEqual(h.stored,
    [["boc.codeSize", "large"],
     ["boc.codeSize", "xlarge"],
     ["boc.codeSize", "small"],
     ["boc.codeSize", "standard"]]);
});

test("runner: already-set named; refusal; DEMO", () => {
  const h = harness({ mode: "large" });
  assert.equal(h.runCodeSizeSlash("large"), true);
  assert.match(h.toasts[0],
    /Already set: code size is large/);
  assert.equal(h.stored.length, 0);
  assert.equal(
    h.runCodeSizeSlash("frobnicate-secret"), false);
  assert.equal(h.state.codeSize, "large");
  assert.equal(h.stored.length, 0);
  assert.ok(!h.toasts[1].includes("frobnicate-secret"));
  const demo = harness({ demo: true });
  assert.equal(demo.runCodeSizeSlash("small"), true);
  assert.equal(demo.state.codeSize, "small");
  assert.equal(demo.stored.length, 0);
  assert.match(demo.toasts[0],
    /DEMO: nothing persists/);
});

test("slash, palette, Settings, CSS, DEMO wiring", () => {
  assert.match(app, /case "codesize": \{/);
  assert.match(app, /runCodeSizeSlash\(rest\)/);
  assert.match(app, /codesize: "Code size/);
  assert.match(app,
    /"font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /"Code size: " \+ label/);
  assert.match(app,
    /"Code size status \(change nothing\)"/);
  /* Mid-turn path: every verb joins immediately,
   * custom wins, an invalid word keeps its text. */
  assert.match(app, /Round 202: \/codesize acts/);
  assert.match(app,
    /parseCodeSizeSlash\(codesizeMatch\[2\]/);
  assert.match(app,
    /cmd\.name\.toLowerCase\(\) === "codesize"/);
  /* Persisted validated, DEMO starts at standard,
   * resolved before first paint. */
  assert.match(app,
    /codeSize: DEMO \? "standard"/);
  assert.match(app,
    /storageGet\("boc\.codeSize"\)/);
  assert.match(themeInit, /boc\.codeSize/);
  assert.match(themeInit, /dataset\.codeSize/);
  /* CSS variable: standard scale is 1, exactly
   * the old rendering. */
  assert.match(css, /--code-size-scale: 1;/);
  assert.match(css,
    /html\[data-code-size="small"\] \{\n  --code-size-scale: 0\.88;/);
  assert.match(css,
    /html\[data-code-size="large"\] \{\n  --code-size-scale: 1\.12;/);
  assert.match(css,
    /html\[data-code-size="xlarge"\] \{\n  --code-size-scale: 1\.25;/);
  assert.equal((css.match(
    /calc\(var\(--code-font-size\) \* var\(--code-size-scale\)\)/g)
    || []).length, 3);
  assert.match(html, /data-codesize-pref="small"/);
  assert.match(html, /data-codesize-pref="standard"/);
  assert.match(html, /data-codesize-pref="large"/);
  assert.match(html, /data-codesize-pref="xlarge"/);
  assert.match(html,
    /<kbd>\/codesize \[status\|small\|standard\|large\|xlarge\|toggle\]<\/kbd>/);
  assert.match(i18n,
    /codesizeGroup: "Code size"/);
  assert.match(i18n,
    /codesizeGroup: "حجم الشيفرة"/);
  assert.match(app, /scene === "codesize-slash"/);
  assert.match(shots,
    /"paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=codesize-slash/);
  assert.match(checks,
    /codesize slash verbs did not fail/);
});
