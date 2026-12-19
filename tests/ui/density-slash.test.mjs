/* Round 187 interface density: zoom (round
 * 184) scaled the fonts too and the spacing
 * itself was fixed — a small laptop could not
 * fit more rows, a large monitor could not add
 * air without bigger type. Now /density
 * [status|compact|comfortable|spacious|toggle],
 * palette entries and Settings -> Appearance
 * share one runner, persisted locally as
 * boc.density (validated, comfortable default,
 * resolved before first paint); DEMO persists
 * nothing and starts comfortable. Display
 * only, every verb acts mid-turn and beside a
 * permission prompt without answering it; font
 * sizes, line heights and terminal/diff
 * spacing never move. Parser, status text and
 * runner exercised for real; wiring and the
 * CSS spacing variables are static contract;
 * the DEMO scene exercises the real handler
 * and the computed transcript gap in
 * check-ui.mjs. UI-only: no core/CLI/shell
 * change (shell still uncompiled on this VM —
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
const css = read("ui/styles.css");
const themeInit = read("ui/theme-init.js");
const i18n = read("ui/i18n.js");
const shots = read("scripts/screenshots.mjs");
const checks = read("scripts/check-ui.mjs");

const helperSrc = app.slice(
  app.indexOf("const DENSITY_MODES"),
  app.indexOf("function parseShellSlash"));

function harness(opts = {}) {
  const state = {
    density: opts.mode || "comfortable",
    turnInFlight: !!opts.turnInFlight,
    pendingPermission: !!opts.pendingPermission,
    promptQueue: opts.queue || [],
  };
  const toasts = [];
  const stored = [];
  const prefBtns = ["compact", "comfortable",
    "spacious"].map((pref) => ({
    attrs: {},
    getAttribute: () => pref,
    setAttribute(k, v) { this.attrs[k] = v; },
  }));
  const rootEl = { dataset: {} };
  const document = {
    documentElement: rootEl,
    querySelectorAll: (sel) =>
      sel === "[data-density-pref]" ? prefBtns : [],
  };
  const make = new Function("state", "toast", "announce",
    "DEMO", "storageSet", "document",
    helperSrc +
    "\nreturn { parseDensitySlash, densityStatusText," +
    " runDensitySlash, applyDensity, validDensity };");
  const api = make(state, (msg) => toasts.push(msg),
    () => {}, !!opts.demo,
    (k, v) => stored.push([k, v]), document);
  return { ...api, state, toasts, stored, rootEl,
    prefBtns };
}

test("bare/status/report only report", () => {
  const h = harness();
  for (const arg of ["", "status", "REPORT", "check"]) {
    assert.deepEqual(h.parseDensitySlash(arg),
      { action: "status" }, arg);
  }
});

test("compact/comfortable/spacious parse, case-insensitively", () => {
  const h = harness();
  assert.deepEqual(h.parseDensitySlash("compact"),
    { action: "set", mode: "compact" });
  for (const arg of ["comfortable", "COMFORTABLE",
      "normal", "default"]) {
    assert.deepEqual(h.parseDensitySlash(arg),
      { action: "set", mode: "comfortable" }, arg);
  }
  assert.deepEqual(h.parseDensitySlash("SPACIOUS"),
    { action: "set", mode: "spacious" });
  assert.deepEqual(h.parseDensitySlash("toggle"),
    { action: "toggle" });
  assert.deepEqual(h.parseDensitySlash("cycle"),
    { action: "toggle" });
});

test("unknown arguments refuse unrepeated", () => {
  const h = harness();
  for (const arg of ["frobnicate-secret",
      "compact please", "tiny", "roomy"]) {
    const parsed = h.parseDensitySlash(arg);
    assert.match(parsed.error, /Usage: \/density/, arg);
    assert.ok(!parsed.error.includes(arg), arg);
    assert.match(parsed.error, /Nothing was changed/, arg);
  }
});

test("status names density, scope and honest limits", () => {
  const h = harness();
  const comfy = h.densityStatusText(
    { mode: "comfortable" });
  assert.match(comfy, /Interface density is comfortable/);
  assert.match(comfy, /\(the default\)/);
  assert.match(comfy, /spacing the app always had/);
  assert.match(comfy, /Font sizes and line heights never/);
  assert.match(comfy, /terminal and diff spacing/);
  assert.match(comfy, /Display only/);
  assert.match(comfy, /Stored locally as boc\.density/);
  const compact = h.densityStatusText(
    { mode: "compact", demo: true });
  assert.match(compact, /is compact/);
  assert.match(compact, /more fits on screen/);
  assert.match(compact, /DEMO: nothing persists/);
  const spacious = h.densityStatusText(
    { mode: "spacious" });
  assert.match(spacious, /more air around them/);
  /* A hand-edited stored value falls back. */
  assert.equal(h.validDensity("bogus"), "comfortable");
  assert.match(h.densityStatusText({ mode: "bogus" }),
    /is comfortable/);
});

test("status mid-turn: queue and permission named", () => {
  const h = harness();
  const text = h.densityStatusText({ mode: "compact",
    turnRunning: true, queued: 2,
    permissionWaiting: true });
  assert.match(text, /A turn is running/);
  assert.match(text, /does not steer or stop it/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /does not answer it/);
  assert.match(h.densityStatusText(
    { mode: "spacious", queued: 1 }),
    /1 queued prompt is unaffected/);
});

test("runner: status changes and stores nothing", () => {
  const h = harness({ mode: "spacious",
    turnInFlight: true, queue: [{ text: "x" }] });
  assert.equal(h.runDensitySlash("status"), true);
  assert.equal(h.state.density, "spacious");
  assert.equal(h.stored.length, 0);
  assert.match(h.toasts[0],
    /Interface density is spacious/);
});

test("runner: compact syncs buttons, dataset, storage", () => {
  const h = harness();
  assert.equal(h.runDensitySlash("compact"), true);
  assert.equal(h.state.density, "compact");
  assert.equal(h.rootEl.dataset.density, "compact");
  assert.equal(h.prefBtns[0].attrs["aria-pressed"], "true");
  assert.equal(h.prefBtns[1].attrs["aria-pressed"], "false");
  assert.equal(h.prefBtns[2].attrs["aria-pressed"], "false");
  assert.deepEqual(h.stored, [["boc.density", "compact"]]);
  assert.match(h.toasts[0],
    /Interface density: compact/);
  assert.match(h.toasts[0],
    /Font sizes are unchanged/);
});

test("runner: toggle cycles compact, comfortable, spacious", () => {
  const h = harness({ mode: "compact" });
  assert.equal(h.runDensitySlash("toggle"), true);
  assert.equal(h.state.density, "comfortable");
  assert.equal(h.runDensitySlash("toggle"), true);
  assert.equal(h.state.density, "spacious");
  assert.equal(h.runDensitySlash("toggle"), true);
  assert.equal(h.state.density, "compact");
  assert.deepEqual(h.stored,
    [["boc.density", "comfortable"],
     ["boc.density", "spacious"],
     ["boc.density", "compact"]]);
});

test("runner: already-set named, stores nothing", () => {
  const h = harness({ mode: "compact" });
  assert.equal(h.runDensitySlash("compact"), true);
  assert.match(h.toasts[0],
    /Already set: interface density is compact/);
  assert.equal(h.stored.length, 0);
});

test("runner: refusal changes nothing; DEMO stores nothing", () => {
  const h = harness({ mode: "spacious" });
  assert.equal(h.runDensitySlash("frobnicate-secret"),
    false);
  assert.equal(h.state.density, "spacious");
  assert.equal(h.stored.length, 0);
  assert.ok(!h.toasts[0].includes("frobnicate-secret"));
  const demo = harness({ demo: true });
  assert.equal(demo.runDensitySlash("compact"), true);
  assert.equal(demo.state.density, "compact");
  assert.equal(demo.stored.length, 0);
  assert.match(demo.toasts[0], /DEMO: nothing persists/);
});

test("CSS: spacing variables swap, comfortable is the old spacing", () => {
  /* Comfortable defaults equal the pre-round-187
   * literals; compact/spacious only respace. */
  assert.match(css, /--space-transcript-gap: 16px;/);
  assert.match(css,
    /html\[data-density="compact"\] \{[^}]*--space-transcript-gap: 10px;/s);
  assert.match(css,
    /html\[data-density="spacious"\] \{[^}]*--space-transcript-gap: 24px;/s);
  assert.match(css,
    /#messages \{[^}]*gap: var\(--space-transcript-gap\)/);
  assert.match(css,
    /#sidebar \{[^}]*padding: var\(--space-sidebar\)/);
  assert.match(css,
    /\.composer-box \{[^}]*padding: var\(--space-composer-y\)/);
  /* Resolved before first paint, validated. */
  assert.match(themeInit, /boc\.density/);
  assert.match(themeInit, /dataset\.density = density/);
  /* State init: validated storage, DEMO comfortable. */
  assert.match(app, /density: DEMO \? "comfortable"/);
  assert.match(app, /storageGet\("boc\.density"\)/);
});

test("slash, palette, Settings, DEMO wiring", () => {
  assert.match(app, /case "density": \{/);
  assert.match(app, /runDensitySlash\(rest\)/);
  assert.match(app, /density: "Interface density/);
  assert.match(app, /"wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /"Interface density: " \+/);
  assert.match(app, /"Density status \(change nothing\)"/);
  /* Mid-turn path: every verb joins immediately,
   * custom wins, an invalid word keeps its text. */
  assert.match(app, /Round 187: \/density acts/);
  assert.match(app, /parseDensitySlash\(densityMatch\[2\]/);
  assert.match(html, /data-density-pref="compact"/);
  assert.match(html, /data-density-pref="comfortable"/);
  assert.match(html, /data-density-pref="spacious"/);
  assert.match(html,
    /<kbd>\/density \[status\|compact\|comfortable\|spacious\|toggle\]<\/kbd>/);
  assert.match(i18n, /densityGroup: "Interface density"/);
  assert.match(i18n, /densityGroup: "كثافة الواجهة"/);
  assert.match(app, /scene === "density-slash"/);
  assert.match(shots, /"follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=density-slash/);
  assert.match(checks, /density slash verbs did not fail/);
});
