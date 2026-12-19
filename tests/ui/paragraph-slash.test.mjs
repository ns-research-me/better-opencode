/* Round 201 paragraph spacing:
 * line height (round 199) spaces
 * the lines within a paragraph
 * and density (round 187)
 * respaces the chrome, but the
 * gap between paragraphs of a
 * long reply was fixed at 10px.
 * Now /paragraph
 * [status|compact|standard|
 * relaxed|toggle], palette
 * entries and Settings ->
 * Appearance share one runner,
 * persisted locally as
 * boc.paragraphSpacing
 * (validated, standard default —
 * the 10px gap the app always
 * had, exactly as before —
 * resolved before first paint);
 * DEMO persists nothing and
 * starts at standard. Transcript
 * paragraphs and lists only:
 * headings, code blocks, thinking
 * text, composer, sidebar, top
 * bar, tool cards, diff,
 * terminal, palette and Settings
 * keep their margins; display
 * only, text/Copy/model payload
 * unchanged; every verb acts
 * mid-turn and beside a
 * permission prompt without
 * answering it. Parser, status
 * text and runner exercised;
 * wiring is static contract; the
 * DEMO scene exercises the real
 * handlers and computed
 * paragraph margins in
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
  app.indexOf("const PARAGRAPH_MODES"),
  app.indexOf("function parseShellSlash"));

function harness(opts = {}) {
  const state = {
    paragraphSpacing: opts.mode || "standard",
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
      sel === "[data-paragraph-pref]" ? prefBtns : [],
  };
  const make = new Function("state", "toast", "announce",
    "DEMO", "storageSet", "document",
    helperSrc +
    "\nreturn { parseParagraphSlash," +
    " paragraphStatusText, runParagraphSlash," +
    " applyParagraphSpacing," +
    " validParagraphSpacingPref };");
  const api = make(state, (msg) => toasts.push(msg),
    () => {}, !!opts.demo,
    (k, v) => stored.push([k, v]), document);
  return { ...api, state, toasts, stored, rootEl,
    prefBtns };
}

test("bare/status/report only report", () => {
  const h = harness();
  for (const arg of ["", "status", "REPORT", "check"]) {
    assert.deepEqual(h.parseParagraphSlash(arg),
      { action: "status" }, arg);
  }
});

test("gaps, aliases and default parse", () => {
  const h = harness();
  for (const arg of ["compact", "standard", "relaxed"]) {
    assert.deepEqual(h.parseParagraphSlash(arg),
      { action: "set", mode: arg }, arg);
  }
  assert.deepEqual(h.parseParagraphSlash("default"),
    { action: "set", mode: "standard" });
  assert.deepEqual(h.parseParagraphSlash("normal"),
    { action: "set", mode: "standard" });
  assert.deepEqual(h.parseParagraphSlash("tight"),
    { action: "set", mode: "compact" });
  assert.deepEqual(h.parseParagraphSlash("loose"),
    { action: "set", mode: "relaxed" });
  assert.deepEqual(h.parseParagraphSlash("wide"),
    { action: "set", mode: "relaxed" });
  assert.deepEqual(h.parseParagraphSlash("toggle"),
    { action: "toggle" });
  assert.deepEqual(h.parseParagraphSlash("cycle"),
    { action: "toggle" });
});

test("unknown arguments refuse unrepeated", () => {
  const h = harness();
  for (const arg of ["frobnicate-secret",
      "huge", "relaxed please", "99", "double"]) {
    const parsed = h.parseParagraphSlash(arg);
    assert.match(parsed.error, /Usage: \/paragraph/,
      arg);
    assert.ok(!parsed.error.includes(arg), arg);
    assert.match(parsed.error, /Nothing was changed/,
      arg);
  }
});

test("hand-edited stored values fall back to standard", () => {
  const h = harness();
  assert.equal(h.validParagraphSpacingPref("bogus"),
    "standard");
  assert.equal(h.validParagraphSpacingPref("huge"),
    "standard");
  assert.equal(h.validParagraphSpacingPref("relaxed"),
    "relaxed");
  assert.equal(h.validParagraphSpacingPref(undefined),
    "standard");
});

test("status names gap and honest limits", () => {
  const h = harness();
  const standard = h.paragraphStatusText(
    { mode: "standard" });
  assert.match(standard,
    /Paragraph spacing is standard/);
  assert.match(standard, /\(the default\)/);
  assert.match(standard, /10px gap/);
  assert.match(standard, /exactly as before/);
  assert.match(standard,
    /Transcript paragraphs and\s+lists only/);
  assert.match(standard,
    /keep\s+their margins either way/);
  assert.match(standard, /\/lineheight\s+spaces/);
  assert.match(standard, /\/density\s+respaces/);
  assert.match(standard, /no\s+bottom margin/);
  assert.match(standard, /Display only/);
  assert.match(standard,
    /Stored locally as\s+boc\.paragraphSpacing/);
  const relaxed = h.paragraphStatusText(
    { mode: "relaxed", demo: true });
  assert.match(relaxed,
    /Paragraph spacing is relaxed/);
  assert.match(relaxed, /18px/);
  assert.match(relaxed, /DEMO: nothing persists/);
  assert.match(h.paragraphStatusText(
    { mode: "bogus" }),
    /Paragraph spacing is standard/);
});

test("status mid-turn: queue and permission named", () => {
  const h = harness();
  const text = h.paragraphStatusText(
    { mode: "compact", turnRunning: true,
      queued: 2, permissionWaiting: true });
  assert.match(text, /A turn is running/);
  assert.match(text, /does not steer\s+or stop it/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /does not answer it/);
  assert.match(h.paragraphStatusText(
    { mode: "relaxed", queued: 1 }),
    /1 queued prompt is unaffected/);
});

test("runner: status changes and stores nothing", () => {
  const h = harness({ mode: "relaxed",
    turnInFlight: true, queue: [{ text: "x" }] });
  assert.equal(h.runParagraphSlash("status"), true);
  assert.equal(h.state.paragraphSpacing, "relaxed");
  assert.equal(h.stored.length, 0);
  assert.match(h.toasts[0],
    /Paragraph spacing is relaxed/);
});

test("runner: relaxed sets dataset, syncs, stores", () => {
  const h = harness();
  assert.equal(h.runParagraphSlash("relaxed"), true);
  assert.equal(h.state.paragraphSpacing, "relaxed");
  assert.equal(h.rootEl.dataset.paragraphSpacing,
    "relaxed");
  assert.equal(h.prefBtns[0].attrs["aria-pressed"],
    "false");
  assert.equal(h.prefBtns[1].attrs["aria-pressed"],
    "false");
  assert.equal(h.prefBtns[2].attrs["aria-pressed"],
    "true");
  assert.deepEqual(h.stored,
    [["boc.paragraphSpacing", "relaxed"]]);
  assert.match(h.toasts[0],
    /Paragraph spacing: relaxed/);
  assert.match(h.toasts[0], /18px/);
  assert.match(h.toasts[0],
    /text\s+itself is untouched/);
});

test("runner: standard restores the default text", () => {
  const h = harness({ mode: "compact" });
  assert.equal(h.runParagraphSlash("standard"), true);
  assert.equal(h.rootEl.dataset.paragraphSpacing,
    "standard");
  assert.match(h.toasts[0], /exactly as before/);
});

test("runner: toggle cycles all three gaps", () => {
  const h = harness({ mode: "standard" });
  for (const want of ["relaxed", "compact", "standard"]) {
    assert.equal(h.runParagraphSlash("toggle"), true);
    assert.equal(h.state.paragraphSpacing, want);
  }
  assert.deepEqual(h.stored,
    [["boc.paragraphSpacing", "relaxed"],
     ["boc.paragraphSpacing", "compact"],
     ["boc.paragraphSpacing", "standard"]]);
});

test("runner: already-set named; refusal; DEMO", () => {
  const h = harness({ mode: "relaxed" });
  assert.equal(h.runParagraphSlash("relaxed"), true);
  assert.match(h.toasts[0],
    /Already set: paragraph spacing is relaxed/);
  assert.equal(h.stored.length, 0);
  assert.equal(
    h.runParagraphSlash("frobnicate-secret"), false);
  assert.equal(h.state.paragraphSpacing, "relaxed");
  assert.equal(h.stored.length, 0);
  assert.ok(!h.toasts[1].includes("frobnicate-secret"));
  const demo = harness({ demo: true });
  assert.equal(demo.runParagraphSlash("compact"), true);
  assert.equal(demo.state.paragraphSpacing, "compact");
  assert.equal(demo.stored.length, 0);
  assert.match(demo.toasts[0],
    /DEMO: nothing persists/);
});

test("slash, palette, Settings, CSS, DEMO wiring", () => {
  assert.match(app, /case "paragraph": \{/);
  assert.match(app, /runParagraphSlash\(rest\)/);
  assert.match(app, /paragraph: "Paragraph spacing/);
  assert.match(app,
    /"lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /"Paragraph spacing: " \+ label/);
  assert.match(app,
    /"Paragraph spacing status \(change nothing\)"/);
  /* Mid-turn path: every verb joins immediately,
   * custom wins, an invalid word keeps its text. */
  assert.match(app, /Round 201: \/paragraph acts/);
  assert.match(app,
    /parseParagraphSlash\(paragraphMatch\[2\]/);
  /* Persisted validated, DEMO starts at standard,
   * resolved before first paint. */
  assert.match(app,
    /paragraphSpacing: DEMO \? "standard"/);
  assert.match(app,
    /storageGet\("boc\.paragraphSpacing"\)/);
  assert.match(themeInit, /boc\.paragraphSpacing/);
  assert.match(themeInit, /dataset\.paragraphSpacing/);
  /* CSS variable: standard is the old 10px gap. */
  assert.match(css, /--paragraph-gap: 10px;/);
  assert.match(css,
    /html\[data-paragraph-spacing="compact"\] \{\n  --paragraph-gap: 5px;/);
  assert.match(css,
    /html\[data-paragraph-spacing="relaxed"\] \{\n  --paragraph-gap: 18px;/);
  assert.match(css,
    /\.msg \.body p \{ margin: 0 0 var\(--paragraph-gap\); \}/);
  assert.match(css,
    /\.msg \.body p:last-child \{ margin-bottom: 0; \}/);
  assert.match(html, /data-paragraph-pref="compact"/);
  assert.match(html, /data-paragraph-pref="standard"/);
  assert.match(html, /data-paragraph-pref="relaxed"/);
  assert.match(html,
    /<kbd>\/paragraph \[status\|compact\|standard\|relaxed\|toggle\]<\/kbd>/);
  assert.match(i18n,
    /paragraphGroup: "Paragraph spacing"/);
  assert.match(i18n,
    /paragraphGroup: "تباعد الفقرات"/);
  assert.match(app, /scene === "paragraph-slash"/);
  assert.match(shots,
    /"font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=paragraph-slash/);
  assert.match(checks,
    /paragraph slash verbs did not fail/);
});
