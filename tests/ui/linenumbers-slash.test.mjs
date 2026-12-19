/* Round 192 line numbers: send key (round
 * 191) made the composer key a preference,
 * but code blocks in the transcript had no
 * line numbers, so a line the agent named
 * meant counting by eye — while the diff
 * pane numbered its lines all along. Now
 * /linenumbers [status|on|off|toggle],
 * palette entries and Settings ->
 * Appearance share one runner, persisted
 * locally as boc.lineNumbers (validated,
 * off default, resolved before first
 * paint); DEMO persists nothing and starts
 * off. The gutter renders beside the <pre>,
 * never inside it, so Copy, selection and
 * find-in-session never include the
 * numbers; display only, every verb acts
 * mid-turn and beside a permission prompt
 * without answering it. Parser, gutter
 * count, status text, runner and the real
 * renderMarkdown exercised; wiring is
 * static contract; the DEMO scene exercises
 * the real handlers in check-ui.mjs.
 * UI-only: no core/CLI/shell change (shell
 * still uncompiled on this VM — missing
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
const css = read("ui/styles.css");
const themeInit = read("ui/theme-init.js");
const shots = read("scripts/screenshots.mjs");
const checks = read("scripts/check-ui.mjs");

const helperSrc = app.slice(
  app.indexOf("const LINENUMBERS_MODES"),
  app.indexOf("function parseShellSlash"));

function harness(opts = {}) {
  const state = {
    lineNumbers: opts.mode || "off",
    turnInFlight: !!opts.turnInFlight,
    pendingPermission: !!opts.pendingPermission,
    promptQueue: opts.queue || [],
  };
  const toasts = [];
  const stored = [];
  const prefBtns = ["on", "off"].map((pref) => ({
    attrs: {},
    getAttribute: () => pref,
    setAttribute(k, v) { this.attrs[k] = v; },
  }));
  const rootEl = { dataset: {} };
  const document = {
    documentElement: rootEl,
    querySelectorAll: (sel) =>
      sel === "[data-linenumbers-pref]" ? prefBtns : [],
  };
  const make = new Function("state", "toast", "announce",
    "DEMO", "storageSet", "document",
    helperSrc +
    "\nreturn { parseLineNumbersSlash," +
    " lineNumbersStatusText, runLineNumbersSlash," +
    " applyLineNumbers, validLineNumbersPref," +
    " codeGutterText };");
  const api = make(state, (msg) => toasts.push(msg),
    () => {}, !!opts.demo,
    (k, v) => stored.push([k, v]), document);
  return { ...api, state, toasts, stored, rootEl,
    prefBtns };
}

test("bare/status/report only report", () => {
  const h = harness();
  for (const arg of ["", "status", "REPORT", "check"]) {
    assert.deepEqual(h.parseLineNumbersSlash(arg),
      { action: "status" }, arg);
  }
});

test("on/off parse, case-insensitively", () => {
  const h = harness();
  for (const arg of ["on", "ON", "show", "yes"]) {
    assert.deepEqual(h.parseLineNumbersSlash(arg),
      { action: "set", mode: "on" }, arg);
  }
  for (const arg of ["off", "OFF", "hide", "no",
      "default"]) {
    assert.deepEqual(h.parseLineNumbersSlash(arg),
      { action: "set", mode: "off" }, arg);
  }
  assert.deepEqual(h.parseLineNumbersSlash("toggle"),
    { action: "toggle" });
  assert.deepEqual(h.parseLineNumbersSlash("flip"),
    { action: "toggle" });
});

test("unknown arguments refuse unrepeated", () => {
  const h = harness();
  for (const arg of ["frobnicate-secret",
      "on please", "always", "enter"]) {
    const parsed = h.parseLineNumbersSlash(arg);
    assert.match(parsed.error, /Usage: \/linenumbers/,
      arg);
    assert.ok(!parsed.error.includes(arg), arg);
    assert.match(parsed.error, /Nothing was changed/,
      arg);
  }
});

test("gutter counts logical lines, at least one", () => {
  const h = harness();
  assert.equal(h.codeGutterText(1), "1");
  assert.equal(h.codeGutterText(4), "1\n2\n3\n4");
  assert.equal(h.codeGutterText(12).split("\n")[11],
    "12");
  assert.equal(h.codeGutterText(0), "1");
  assert.equal(h.codeGutterText(-3), "1");
  assert.equal(h.codeGutterText("bogus"), "1");
  /* A hand-edited stored value falls back. */
  assert.equal(h.validLineNumbersPref("bogus"), "off");
  assert.equal(h.validLineNumbersPref("on"), "on");
});

test("renderMarkdown: gutter beside, never inside, the pre", () => {
  const escSrc = app.slice(app.indexOf("function esc(s)"),
    app.indexOf("\n}", app.indexOf("function esc(s)")) + 2);
  const mdSrc = app.slice(
    app.indexOf("function renderMarkdown(text)"),
    app.indexOf("function wireCopyButtons"));
  const make = new Function(
    escSrc + "\n" + helperSrc +
    "\n" + mdSrc + "\nreturn renderMarkdown;");
  const renderMarkdown = make();
  const out = renderMarkdown(
    "Line 3 prints:\n\n```rust\nfn main() {\n" +
    "    let total = add(2, 3);\n" +
    "    println!(\"{total}\");\n}\n```");
  assert.match(out,
    /<div class="code-gutter" aria-hidden="true">1\n2\n3\n4<\/div>/);
  const pre = out.slice(out.indexOf("<pre>") + 5,
    out.indexOf("</pre>"));
  /* esc() entity-escapes quotes; the DOM
   * textContent Copy reads decodes them back
   * to exactly the code (asserted in the
   * DEMO scene). */
  assert.equal(pre,
    "fn main() {\n    let total = add(2, 3);\n" +
    "    println!(&quot;{total}&quot;);\n}");
  assert.ok(!pre.includes("1\n2\n3\n4"));
  /* An empty block still gets its one number. */
  assert.match(renderMarkdown("```\n```"),
    /code-gutter" aria-hidden="true">1<\/div>/);
});

test("status names mode and honest limits", () => {
  const h = harness();
  const off = h.lineNumbersStatusText({ mode: "off" });
  assert.match(off, /Line numbers are off/);
  assert.match(off, /\(the default\)/);
  assert.match(off, /counting by eye/);
  assert.match(off, /diff pane and/);
  assert.match(off, /tool-card output/);
  assert.match(off, /\/wrap on/);
  assert.match(off, /Display only/);
  assert.match(off,
    /Stored locally as boc\.lineNumbers/);
  const on = h.lineNumbersStatusText(
    { mode: "on", demo: true });
  assert.match(on, /are on/);
  assert.match(on, /Copy, selection and/);
  assert.match(on, /DEMO: nothing persists/);
  assert.match(h.lineNumbersStatusText(
    { mode: "bogus" }), /are off/);
});

test("status mid-turn: queue and permission named", () => {
  const h = harness();
  const text = h.lineNumbersStatusText(
    { mode: "on", turnRunning: true,
      queued: 2, permissionWaiting: true });
  assert.match(text, /A turn is running/);
  assert.match(text, /does not steer or stop it/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /does not answer it/);
  assert.match(h.lineNumbersStatusText(
    { mode: "off", queued: 1 }),
    /1 queued prompt is unaffected/);
});

test("runner: status changes and stores nothing", () => {
  const h = harness({ mode: "on",
    turnInFlight: true, queue: [{ text: "x" }] });
  assert.equal(h.runLineNumbersSlash("status"), true);
  assert.equal(h.state.lineNumbers, "on");
  assert.equal(h.stored.length, 0);
  assert.match(h.toasts[0], /Line numbers are on/);
});

test("runner: on syncs buttons, dataset, storage", () => {
  const h = harness();
  assert.equal(h.runLineNumbersSlash("on"), true);
  assert.equal(h.state.lineNumbers, "on");
  assert.equal(h.rootEl.dataset.lineNumbers, "on");
  assert.equal(h.prefBtns[0].attrs["aria-pressed"],
    "true");
  assert.equal(h.prefBtns[1].attrs["aria-pressed"],
    "false");
  assert.deepEqual(h.stored,
    [["boc.lineNumbers", "on"]]);
  assert.match(h.toasts[0], /Line numbers: on/);
  assert.match(h.toasts[0],
    /Copy never includes the numbers/);
});

test("runner: toggle flips both ways", () => {
  const h = harness();
  assert.equal(h.runLineNumbersSlash("toggle"), true);
  assert.equal(h.state.lineNumbers, "on");
  assert.equal(h.runLineNumbersSlash("toggle"), true);
  assert.equal(h.state.lineNumbers, "off");
  assert.deepEqual(h.stored,
    [["boc.lineNumbers", "on"],
     ["boc.lineNumbers", "off"]]);
  assert.match(h.toasts[1], /exactly as before/);
});

test("runner: already-set named, stores nothing", () => {
  const h = harness({ mode: "on" });
  assert.equal(h.runLineNumbersSlash("on"), true);
  assert.match(h.toasts[0],
    /Already set: line numbers are on/);
  assert.equal(h.stored.length, 0);
});

test("runner: refusal changes nothing; DEMO stores nothing", () => {
  const h = harness({ mode: "on" });
  assert.equal(
    h.runLineNumbersSlash("frobnicate-secret"), false);
  assert.equal(h.state.lineNumbers, "on");
  assert.equal(h.stored.length, 0);
  assert.ok(!h.toasts[0].includes("frobnicate-secret"));
  const demo = harness({ demo: true });
  assert.equal(demo.runLineNumbersSlash("on"), true);
  assert.equal(demo.state.lineNumbers, "on");
  assert.equal(demo.stored.length, 0);
  assert.match(demo.toasts[0],
    /DEMO: nothing persists/);
});

test("slash, palette, Settings, DEMO wiring", () => {
  assert.match(app, /case "linenumbers": \{/);
  assert.match(app, /runLineNumbersSlash\(rest\)/);
  assert.match(app, /linenumbers: "Line numbers/);
  assert.match(app,
    /"sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /"Line numbers: " \+ label/);
  assert.match(app,
    /"Line numbers status \(change nothing\)"/);
  /* Mid-turn path: every verb joins immediately,
   * custom wins, an invalid word keeps its text. */
  assert.match(app, /Round 192: \/linenumbers acts/);
  assert.match(app,
    /parseLineNumbersSlash\(linenumbersMatch\[2\]/);
  /* Gutter outside the pre; find skips it; CSS
   * shows it only while the preference is on. */
  assert.match(app, /class="code-gutter" aria-hidden="true"/);
  assert.match(app, /\.code-head, \.code-gutter,/);
  assert.match(css,
    /html\[data-line-numbers="on"\] \.code-gutter/);
  assert.match(css, /\.code-gutter \{ display: none;/);
  assert.match(css, /user-select: none;/);
  /* Persisted validated, DEMO starts off,
   * resolved before first paint. */
  assert.match(app, /lineNumbers: DEMO \? "off"/);
  assert.match(app, /storageGet\("boc\.lineNumbers"\)/);
  assert.match(themeInit, /boc\.lineNumbers/);
  assert.match(themeInit, /dataset\.lineNumbers/);
  assert.match(html, /data-linenumbers-pref="on"/);
  assert.match(html, /data-linenumbers-pref="off"/);
  assert.match(html,
    /<kbd>\/linenumbers \[status\|on\|off\|toggle\]<\/kbd>/);
  assert.match(i18n, /lineNumbersGroup: "Line numbers"/);
  assert.match(i18n, /lineNumbersGroup: "أرقام الأسطر"/);
  assert.match(app, /scene === "linenumbers-slash"/);
  assert.match(shots,
    /"sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=linenumbers-slash/);
  assert.match(checks,
    /linenumbers slash verbs did not fail/);
});
